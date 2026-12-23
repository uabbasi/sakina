#!/usr/bin/env python3
"""Receive reviewed study snapshots locally or analyze collected JSON files.

Run "serve PRIVATE_DIR" behind your own HTTPS endpoint for POST /v1/study.
The receiver listens only on 127.0.0.1 and writes no request logs. Disable
proxy logs and restrict access at your proxy. Use a private, empty directory.
Each revision is immutable. Set a retention policy for the collected files.

Run "analyze FILE_OR_DIR ..." for aggregate results, one latest report per
random study ID. Elapsed time starts at opt-in. For each deadline, eligible
counts full windows. Divide reached or returned by eligible. Pending counts
shorter windows, including any early successes. Across the full cohort,
observed_hits includes early successes, known_misses requires a complete
window, and unknown counts shorter windows without a recorded hit. Returns
are measured only among people with a useful action in the first 24 hours.

Dwell buckets are upper bounds for the sum of within-session gaps of at most
60 seconds. Longer gaps and closed-app time are unknown. Setup skips form a
separate group. An incomplete snapshot can mean someone is still in setup.
Only participants who sent reports are represented.
"""

import argparse
from collections import Counter
from http.server import BaseHTTPRequestHandler, HTTPServer
import json
import os
from pathlib import Path
import stat
import tempfile
import uuid

LIMIT = 8192
MAX_FILES = 2048
FIELDS = {"version", "pilot_id", "revision", "through_seconds", "through_days",
          "returned_day_1", "returned_day_7", "last", "steps"}
ACTIONS = ("welcome", "look_preview", "sample_opened", "quick_start", "connect", "source_review", "source_ready", "graph_review",
           "graph_preview", "graph_saved", "graph_opened", "ready", "setup_complete",
           "first_use", "follow_up", "retry", "skip")
USEFUL = {"first_use", "follow_up", "graph_saved"}
BOUNDS = ("5s", "15s", "30s", "60s", "120s", "300s", "600s", "900s",
          "under_24h", "24h_or_later")


def check(ok):
    if not ok:
        raise ValueError("Invalid or conflicting study report.")


def unique_fields(pairs):
    result = dict(pairs)
    check(len(result) == len(pairs))
    return result


def used_on_day_zero(report):
    return any(k in USEFUL and step["first"] != "24h_or_later"
               for k, step in report["steps"].items())


def parse(raw):
    check(len(raw) <= LIMIT)
    try:
        r = json.loads(raw.decode("utf-8"), object_pairs_hook=unique_fields)
    except RecursionError:
        raise ValueError("Invalid report.") from None
    check(isinstance(r, dict) and r.keys() == FIELDS)
    check(isinstance(r["pilot_id"], str))
    ident = uuid.UUID(r["pilot_id"])
    check(ident.version == 4 and str(ident) == r["pilot_id"])
    check(type(r["version"]) is int and r["version"] == 1)
    check(type(r["revision"]) is int and 1 <= r["revision"] < 2**32)
    days, secs = r["through_days"], r["through_seconds"]
    check(type(days) is int and 0 <= days <= 8)
    check(type(secs) is int and secs in (0, 30, 300, 900) and (days == 0 or secs == 900))
    steps = r["steps"]
    check(isinstance(steps, dict) and "welcome" in steps and set(steps) <= set(ACTIONS))
    check(isinstance(r["last"], str) and r["last"] in steps)
    max_bucket = "24h_or_later" if days else {0: "30s", 30: "300s", 300: "900s", 900: "under_24h"}[secs]
    allowed = BOUNDS[:BOUNDS.index(max_bucket) + 1]
    for step in steps.values():
        check(isinstance(step, dict) and step.keys() == {"count", "dwell", "first"})
        check(type(step["count"]) is int and 1 <= step["count"] <= 255)
        check(step["first"] in allowed and (step["dwell"] is None or step["dwell"] in allowed))
    check(steps["welcome"]["first"] == "5s")
    check(sum(s["count"] for s in steps.values()) <= r["revision"])
    returns = 0
    for day in (1, 7):
        returned = r[f"returned_day_{day}"]
        check(type(returned) is bool)
        check(not returned or (days >= day and used_on_day_zero(r)))
        returns += int(returned)
    if returns:
        check(sum(s["count"] for k, s in steps.items() if k in USEFUL) > returns)
    return r


def read(path):
    check(stat.S_ISREG(path.lstat().st_mode))
    with path.open("rb") as fp:
        return parse(fp.read(LIMIT + 1))


def collect(paths):
    unique = {}
    for path in paths:
        check(not path.is_symlink())
        for item in path.glob("*.json") if path.is_dir() else [path]:
            report = read(item)
            key = (report["pilot_id"], report["revision"])
            check(unique.setdefault(key, report) == report)
    latest = {}
    for key in sorted(unique):
        latest[key[0]] = unique[key]
    return list(latest.values())


def outcomes(windows, label):
    # The full-window rate and the known outcome counts answer different questions.
    eligible = hits = observed = pending = unknown = 0
    for mature, hit in windows:
        observed += hit
        if mature:
            eligible += 1
            hits += hit
        else:
            pending += 1
            unknown += int(not hit)
    return {"eligible": eligible, label: hits, "pending": pending,
            "observed_hits": observed, "known_misses": eligible - hits, "unknown": unknown}


def milestone(reports, seconds):
    bounds = BOUNDS[:BOUNDS.index(f"{seconds}s") + 1]
    counts, observed = Counter(), Counter()
    windows = []
    for report in reports:
        mature = report["through_seconds"] >= seconds
        events = {k for k, step in report["steps"].items() if step["first"] in bounds}
        observed.update(events)
        if mature:
            counts.update(events)
        if seconds == 30:
            hit = bool(events & {"look_preview", "sample_opened", "connect"})
        elif seconds == 300:
            hit = "setup_complete" in events and bool(events & {"graph_saved", "first_use"})
        else:
            hit = "follow_up" in events or {"graph_saved", "graph_opened"} <= events
        windows.append((mature, hit))
    return {**outcomes(windows, "reached"),
            "actions": {k: counts[k] for k in ACTIONS},
            "observed_actions": {k: observed[k] for k in ACTIONS}}


def analyze(reports):
    # A shortcut can also emit setup_complete. Give explicit skips precedence.
    skipped = sum("skip" in r["steps"] for r in reports)
    incomplete = [r for r in reports if not {"setup_complete", "skip"}.intersection(r["steps"])]
    result = {
        "reports": len(reports),
        "milestones": {f"{n}s": milestone(reports, n) for n in (30, 300, 900)},
        "setup": {"skipped": skipped, "completed": len(reports) - skipped - len(incomplete),
                  "incomplete": len(incomplete)},
        "last_before_completion": Counter(r["last"] for r in incomplete),
        "actions": {},
    }
    for event in ACTIONS:
        steps = [r["steps"][event] for r in reports if event in r["steps"]]
        result["actions"][event] = {
            "participants": len(steps),
            "count": sum(s["count"] for s in steps),
            "first": Counter(s["first"] for s in steps),
            "dwell": Counter(s["dwell"] or "unknown" for s in steps),
        }
    cohort = [r for r in reports if used_on_day_zero(r)]
    for day in (1, 7):
        windows = ((r["through_days"] >= day + 1, r[f"returned_day_{day}"]) for r in cohort)
        result[f"day_{day}"] = outcomes(windows, "returned")
    return result


def receive(folder, data):
    target = folder / f'{data["pilot_id"]}-{data["revision"]}.json'
    if target.exists():
        return 204 if read(target) == data else 409
    if sum(1 for _ in folder.iterdir()) >= MAX_FILES:
        return 507
    # Create a private file and publish without replacing any existing file.
    with tempfile.NamedTemporaryFile(dir=folder) as temp:
        temp.write(json.dumps(data, separators=(",", ":")).encode())
        temp.flush()
        os.link(temp.name, target)
    return 204


class Receiver(HTTPServer):
    def handle_error(self, request, client_address):
        pass  # No addresses, request data or exception messages in logs.


class Handler(BaseHTTPRequestHandler):
    timeout = 5

    def log_message(self, *args):
        pass

    def send_error(self, code, *args, **kwargs):
        self.finish_empty(code)

    def finish_empty(self, status):
        self.send_response_only(status)
        self.send_header("Content-Length", "0")
        self.send_header("Connection", "close")
        self.end_headers()
        self.close_connection = True

    def do_POST(self):
        if self.path != "/v1/study":
            return self.finish_empty(404)
        if "Origin" in self.headers:
            return self.finish_empty(403)
        if len(self.headers.get_all("Content-Type", [])) != 1 or self.headers.get_content_type() != "application/json":
            return self.finish_empty(415)
        length = self.headers.get("Content-Length", "")
        if ("Transfer-Encoding" in self.headers or len(self.headers.get_all("Content-Length", [])) != 1
                or not length.isascii() or not length.isdigit()):
            return self.finish_empty(400)
        if len(length) > 4 or int(length) > LIMIT:
            return self.finish_empty(413)
        try:
            body = self.rfile.read(int(length))
            check(len(body) == int(length))
            status = receive(self.server.folder, parse(body))
        except ValueError:
            status = 400
        except OSError:
            status = 503
        self.finish_empty(status)


def server(folder, port):
    check(os.name == "posix")
    folder.mkdir(mode=0o700, exist_ok=True)
    info = folder.lstat()
    check(stat.S_ISDIR(info.st_mode) and not info.st_mode & 0o077 and info.st_uid == os.getuid())
    api = Receiver(("127.0.0.1", port), Handler)
    api.folder = folder
    return api


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="cmd", required=True)
    listen = commands.add_parser("serve", help="Receive on loopback and store up to 2048 immutable JSON files.")
    listen.add_argument("private_dir", type=Path, help="New directory or owner-only directory with mode 0700.")
    listen.add_argument("--port", type=int, default=8765)
    analyze_files = commands.add_parser("analyze", help="Print counts without participant identifiers.")
    analyze_files.add_argument("paths", type=Path, nargs="+")
    args = parser.parse_args()
    try:
        if args.cmd == "serve":
            with server(args.private_dir, args.port) as api:
                print(f"Accepting POST at http://127.0.0.1:{api.server_port}/v1/study", flush=True)
                api.serve_forever()
        else:
            print(json.dumps(analyze(collect(args.paths)), indent=2))
    except KeyboardInterrupt:
        pass
    except (OSError, ValueError, OverflowError):
        parser.error("Check the study files, directory permissions and port. No partial analysis was produced.")


if __name__ == "__main__":
    main()
