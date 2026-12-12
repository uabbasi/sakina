#!/usr/bin/env python3
"""Daybook family backup receiver.

Listens on 127.0.0.1 only and is reached through `tailscale serve`, which sets
Tailscale-User-Login from the WireGuard peer's identity and strips any copy the
client sent. A person is enrolled when ~/.local/share/daybook/<login>/ exists.
Each install uploads into <login>/<installId>/YYYY-MM-DD.json, and nothing is ever deleted. POST /v1/archive/<installId>
moves one of the caller's files from elsewhere (no platform in any file) to daybook-imported/<login>/<installId> beside DATA.

Local run for the Android emulator using disposable test data:
    DAYBOOK_DATA=/tmp/daybook-dev python3 server/daybook_backup.py --dev-login me@example.com
    adb reverse tcp:8787 tcp:8787      # the app then uses http://127.0.0.1:8787
Requests without a Tailscale-User-Login header then count as that login, and its folder is created.
"""
import argparse
import hashlib
import json
import os
import re
import sys
import tempfile
import threading
from datetime import date, datetime
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

DATA = Path(os.environ.get("DAYBOOK_DATA", "~/.local/share/daybook")).expanduser()
IMPORTED = DATA.parent / "daybook-imported"  # merged files from elsewhere, moved out of the listing; never deleted
PORT = int(os.environ.get("DAYBOOK_PORT", "8787"))
MAX_BYTES = 10 * 1024 * 1024
LIST_MAX = 60
DEV_LOGIN = None
LOGIN = re.compile(r"[A-Za-z0-9_%+-][A-Za-z0-9._%+-]*@[A-Za-z0-9.-]+")
UUID = r"[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}"
NAME = r"\d{4}-\d{2}-\d{2}(?:-\d{6})?"
INSTALL = re.compile(UUID)
GET_ONE = re.compile(rf"/v1/backup/({UUID})/({NAME})")
ARCHIVE = re.compile(r"/v1/archive/([^/]*)")
MOOD_DEFS = ("moods", "groups", "activities", "scales", "goals")  # schema 4's definition lists, beside "entries"
# ponytail: one lock for every user; five phones writing a few times a day never contend.
lock = threading.Lock()


def order(name):
    """Sort key, oldest first: a day's timestamped earlier copies, then that day's own file."""
    return name[:10], len(name) == 10, name


def backups(d):
    """An install folder's backup files, newest first."""
    return sorted((p for p in d.glob("*.json") if re.fullmatch(NAME, p.stem)),
                  key=lambda p: order(p.stem), reverse=True)


def entries(doc):
    """A fast is identified by its start, so ending it or changing its end doesn't drop it. Mood rows (schema 4) are
    identified by uid, and definitions by their list too, so deleting an entry, or deleting or replacing an activity,
    keeps the day's earlier copy; an edit doesn't."""
    mood = doc.get("mood", {})
    return ({("fast", s["startEpochMillis"]) for s in doc["sessions"]}
            | {("weight", w["recordedEpochMillis"], w["weightKg"]) for w in doc["weights"]}
            | {("mood", e["uid"]) for e in mood.get("entries", [])}
            | {("def", kind, r["uid"]) for kind in MOOD_DEFS for r in mood.get(kind, [])})


def mood_entries(doc, kind="entries"):
    mood = doc.get("mood")
    rows = mood.get(kind) if isinstance(mood, dict) else None
    return len(rows) if isinstance(rows, list) else 0


def uid_rows(rows):
    return isinstance(rows, list) and all(isinstance(r, dict) and type(r.get("uid")) is str for r in rows)


def body_ok(doc):
    s, w = doc.get("sessions"), doc.get("weights")
    mood = doc.get("mood", {"entries": []})  # optional: schema 3 has none
    return (isinstance(s, list) and isinstance(w, list)
            and all(isinstance(r, dict) and type(r.get("startEpochMillis")) is int for r in s)
            and all(isinstance(r, dict) and type(r.get("recordedEpochMillis")) is int
                    and type(r.get("weightKg")) in (int, float) for r in w)
            and isinstance(mood, dict) and uid_rows(mood.get("entries"))
            and all(uid_rows(mood.get(kind, [])) for kind in MOOD_DEFS))


def from_elsewhere(d):
    """A file from elsewhere (FAMILY_PLAN): no file in the install folder names a platform. A phone's always does, and
    a file that can't be read counts as a phone's, so it's never moved."""
    files = list(d.glob("*.json"))
    for p in files:
        try:
            doc = json.loads(p.read_bytes())
        except ValueError:
            return False
        if not isinstance(doc, dict) or doc.get("platform"):
            return False
    return bool(files)


def summary(p):
    s = p.stat()
    try:
        doc = json.loads(p.read_bytes())
        # activities and groups let a file of mood definitions only say what it holds in the app's Restore list
        counts = {"sessions": len(doc["sessions"]), "weights": len(doc["weights"]), "moodEntries": mood_entries(doc),
                  "activities": mood_entries(doc, "activities"), "groups": mood_entries(doc, "groups")}
    except (ValueError, KeyError, TypeError, AttributeError):  # a hand-copied file that isn't a backup lists as empty
        doc, counts = {}, {"sessions": 0, "weights": 0, "moodEntries": 0, "activities": 0, "groups": 0}
    return {"name": p.stem, "savedAt": int(s.st_mtime * 1000), "bytes": s.st_size, **counts,
            **{k: doc.get(k) for k in ("platform", "device", "appVersion")}}


def listing(user):
    """Only UUID-named folders, so sandbox/ never shows; newest install first."""
    installs = [{"id": d.name, "first": files[-1].stem[:10], "backups": [summary(p) for p in files[:LIST_MAX]]}
                for d in user.iterdir() if INSTALL.fullmatch(d.name) and (files := backups(d))]
    installs.sort(key=lambda i: order(i["backups"][0]["name"]), reverse=True)
    return {"login": user.name, "installs": installs, "accountBoundUploads": True}


def write_atomic(d, name, body):
    fd, tmp = tempfile.mkstemp(dir=d, prefix=".tmp-")
    try:
        with os.fdopen(fd, "wb") as f:
            f.write(body)
            f.flush()
            os.fsync(f.fileno())
        os.replace(tmp, d / name)
    except BaseException:
        os.unlink(tmp)
        raise
    dfd = os.open(d, os.O_DIRECTORY)
    try:
        os.fsync(dfd)
    finally:
        os.close(dfd)


class Handler(BaseHTTPRequestHandler):
    timeout = 30  # drop stalled connections instead of pinning a thread

    def reply(self, code, obj=None, body=None, name=None):
        body = body if body is not None else json.dumps(obj).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        if name:
            self.send_header("X-Daybook-Backup", name)
        self.end_headers()
        self.wfile.write(body)

    def user_dir(self):
        login = self.headers.get("Tailscale-User-Login") or DEV_LOGIN
        if not login:
            return self.reply(401, {"error": "no_identity"})
        if not LOGIN.fullmatch(login):
            return self.reply(400, {"error": "bad_login"})
        d = DATA / login
        if not d.is_dir():
            return self.reply(403, {"error": "not_enrolled", "login": login})
        return d

    def do_GET(self):
        path = urlsplit(self.path).path
        if path == "/v1/health":
            return self.reply(200, {"ok": True})
        user = self.user_dir()
        if user is None:
            return
        if path == "/v1/backups":
            return self.reply(200, listing(user))
        m = GET_ONE.fullmatch(path)
        p = m and user / m[1] / f"{m[2]}.json"
        if not p or not p.is_file():
            return self.reply(404, {"error": "not_found"})
        self.reply(200, body=p.read_bytes(), name=p.stem)

    def do_PUT(self):
        url = urlsplit(self.path)
        if url.path not in ("/v1/backup", "/v1/account-backup"):
            return self.reply(404, {"error": "not_found"})
        user = None
        if url.path == "/v1/account-backup":
            # New clients use a distinct route so an older receiver cannot silently ignore the account constraint.
            user = self.user_dir()
            if user is None:
                return
            if self.headers.get_all("X-Daybook-Expected-Login") != [user.name]:
                self.close_connection = True
                return self.reply(412, {"error": "account_changed"})
        length = self.headers.get("Content-Length")
        if length is None or not length.isdigit():
            return self.reply(411, {"error": "length_required"})
        if int(length) > MAX_BYTES:
            self.close_connection = True
            return self.reply(413, {"error": "too_large", "max": MAX_BYTES})
        # Legacy clients expect the body consumed before an enrollment refusal.
        body = self.rfile.read(int(length))
        if user is None:
            user = self.user_dir()
            if user is None:
                return
        install = self.headers.get("X-Daybook-Install", "")
        if not INSTALL.fullmatch(install):
            return self.reply(400, {"error": "bad_install"})
        try:
            doc = json.loads(body)
        except ValueError:
            return self.reply(400, {"error": "bad_json"})
        version = doc.get("schemaVersion") if isinstance(doc, dict) else None
        if type(version) is not int or version < 1:
            return self.reply(400, {"error": "bad_schema"})
        if not body_ok(doc):
            return self.reply(400, {"error": "bad_body"})
        if not doc["sessions"] and not doc["weights"] and not mood_entries(doc):
            return self.reply(422, {"error": "empty"})
        sandbox = parse_qs(url.query).get("sandbox") == ["1"]
        d = user / "sandbox" / install if sandbox else user / install
        name = date.today().isoformat()
        with lock:
            bound = [p.parent.name for p in DATA.glob(f"*/{install}") if p.parent != user]
            if bound and not sandbox:
                return self.reply(409, {"error": "wrong_login", "boundTo": bound[0], "login": user.name})
            try:
                d.mkdir(mode=0o700, parents=True, exist_ok=True)
                cur = d / f"{name}.json"
                if cur.exists() and not entries(json.loads(cur.read_bytes())) <= entries(doc):
                    keep = d / f"{name}-{datetime.now():%H%M%S}.json"
                    if keep.exists():  # a second drop in the same second; the phone retries later
                        return self.reply(503, {"error": "busy"})
                    os.replace(cur, keep)
                write_atomic(d, cur.name, body)
            except OSError:
                return self.reply(507, {"error": "server_storage"})
        self.reply(200, {"name": name, "bytes": len(body), "sha256": hashlib.sha256(body).hexdigest(),
                         "login": user.name, "install": install})

    def do_POST(self):
        """The app asks this once it has brought back a file from elsewhere, so the row leaves Restore. Moves, never deletes."""
        url = urlsplit(self.path)
        m = ARCHIVE.fullmatch(url.path)
        if not m:
            return self.reply(404, {"error": "not_found"})
        user = self.user_dir()
        if user is None:
            return
        install = m[1]
        if not INSTALL.fullmatch(install):
            return self.reply(400, {"error": "bad_install"})
        if parse_qs(url.query).get("sandbox") == ["1"]:  # a test build never moves real history
            return self.reply(403, {"error": "sandbox"})
        src, dst = user / install, IMPORTED / user.name / install  # by login, so an archived folder says whose it was
        with lock:
            if not src.is_dir():  # another login's install isn't found here; one already moved is done
                return self.reply(200, {"install": install, "moved": False}) if dst.is_dir() else self.reply(404, {"error": "not_found"})
            if not from_elsewhere(src):
                return self.reply(409, {"error": "phone_install"})
            if dst.exists():
                return self.reply(409, {"error": "exists"})
            try:
                dst.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
                os.rename(src, dst)
            except OSError:
                return self.reply(507, {"error": "server_storage"})
        self.reply(200, {"install": install, "moved": True})

    def log_message(self, fmt, *args):  # stderr -> journald; never logs bodies
        login = self.headers.get("Tailscale-User-Login", "-") if hasattr(self, "headers") else "-"
        sys.stderr.write(f"{login} {fmt % args}\n")


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--dev-login", help="local testing only: the login for requests without a Tailscale header")
    DEV_LOGIN = ap.parse_args().dev_login
    if DEV_LOGIN and not LOGIN.fullmatch(DEV_LOGIN):
        ap.error("--dev-login must look like an email address")
    DATA.mkdir(mode=0o700, parents=True, exist_ok=True)
    if DEV_LOGIN:
        (DATA / DEV_LOGIN).mkdir(mode=0o700, exist_ok=True)
    ThreadingHTTPServer(("127.0.0.1", PORT), Handler).serve_forever()
