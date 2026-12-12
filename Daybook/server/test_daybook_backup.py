import http.client
import json
import os
import tempfile
import threading
import unittest
from datetime import date, datetime
from http.server import ThreadingHTTPServer
from pathlib import Path

import daybook_backup as rx

ME, OTHER = "me@example.com", "other@example.com"
A, B = "0b6f1c2e-6a53-4c1e-9d2f-5a7e9b1c3d40", "7d2a9e4f-1b3c-4e5d-8f6a-0c1b2d3e4f50"
SAMPLE = (Path(__file__).parent / "testdata" / "backup-v3.json").read_bytes()
SAMPLE4 = (Path(__file__).parent / "testdata" / "backup-v4.json").read_bytes()  # read-only, shared with the app's tests
TODAY = date.today().isoformat()


def variant(sample=SAMPLE, **changes):
    doc = json.loads(sample)
    doc.update(changes)
    return json.dumps(doc).encode()


def mood_variant(**changes):
    """The v4 sample with its mood lists changed."""
    doc = json.loads(SAMPLE4)
    doc["mood"].update(changes)
    return json.dumps(doc).encode()


class ReceiverTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        rx.DATA, rx.IMPORTED = Path(self.tmp.name) / "daybook", Path(self.tmp.name) / "daybook-imported"
        (rx.DATA / ME).mkdir(parents=True)
        self.server = ThreadingHTTPServer(("127.0.0.1", 0), rx.Handler)
        threading.Thread(target=self.server.serve_forever, daemon=True).start()

    def tearDown(self):
        rx.DEV_LOGIN = None
        self.server.shutdown()
        self.server.server_close()
        self.tmp.cleanup()

    def call(self, method, path, body=None, login=ME, install=A, expected_login=None):
        c = http.client.HTTPConnection("127.0.0.1", self.server.server_port, timeout=5)
        h = {}
        if login:
            h["Tailscale-User-Login"] = login
        if expected_login is not None:
            h["X-Daybook-Expected-Login"] = expected_login
        if install:
            h["X-Daybook-Install"] = install
        c.request(method, path, body=body, headers=h)
        r = c.getresponse()
        return r.status, r.read(), r

    def put(self, body=SAMPLE, **kw):
        status, raw, _ = self.call("PUT", kw.pop("path", "/v1/backup"), body, **kw)
        return status, json.loads(raw)

    def installs(self, login=ME):
        return json.loads(self.call("GET", "/v1/backups", login=login)[1])["installs"]

    def test_identity_gates(self):
        self.assertEqual(self.call("GET", "/v1/health", login=None)[0], 200)
        self.assertEqual(self.call("GET", "/v1/backups", login=None)[0], 401)
        for bad in ["../x@y", "a/b@c", ".hidden@x", "nobody"]:
            self.assertEqual(self.call("GET", "/v1/backups", login=bad)[0], 400, bad)
        status, body, _ = self.call("GET", "/v1/backups", login="stranger@example.com")
        self.assertEqual((status, json.loads(body)["login"]), (403, "stranger@example.com"))

    def test_dev_login_only_fills_a_missing_header(self):
        rx.DEV_LOGIN = ME
        status, body, _ = self.call("GET", "/v1/backups", login=None)
        self.assertEqual((status, json.loads(body)["login"]), (200, ME))
        self.assertEqual(self.call("GET", "/v1/backups", login=OTHER)[0], 403)

    def test_put_then_restore(self):
        status, reply = self.put()
        self.assertEqual(status, 200)
        self.assertEqual({k: reply[k] for k in ("name", "login", "install", "bytes")},
                         {"name": TODAY, "login": ME, "install": A, "bytes": len(SAMPLE)})
        status, body, r = self.call("GET", f"/v1/backup/{A}/{TODAY}")
        self.assertEqual((status, body, r.getheader("X-Daybook-Backup")), (200, SAMPLE, TODAY))
        for path in ["/v1/backup/latest", f"/v1/backup/{A}/../../etc", f"/v1/backup/{A}/2020-01-01",
                     f"/v1/backup/{A.upper()}/{TODAY}"]:
            self.assertEqual(self.call("GET", path)[0], 404, path)
        [install] = self.installs()
        self.assertEqual((install["id"], install["first"]), (A, TODAY))
        [b] = install["backups"]
        self.assertEqual({k: b[k] for k in ("name", "sessions", "weights", "platform", "device", "appVersion")},
                         {"name": TODAY, "sessions": 2, "weights": 1, "platform": "android",
                          "device": "Pixel 10 Pro", "appVersion": "1.2.0 (1790380800)"})
        self.assertEqual(sorted(os.listdir(rx.DATA / ME / A)), [f"{TODAY}.json"])  # no temp files left

    def test_account_bound_first_upload_checks_the_current_login(self):
        (rx.DATA / OTHER).mkdir()
        route = "/v1/account-backup"
        status, raw, _ = self.call("GET", "/v1/backups", login=ME)
        self.assertEqual(status, 200)
        advertised = json.loads(raw)
        self.assertIs(advertised["accountBoundUploads"], True)
        login = advertised["login"]
        for expected in [None, "", login]:
            status, reply = self.put(path=route, login=OTHER, expected_login=expected)
            self.assertEqual((status, reply), (412, {"error": "account_changed"}))
        self.assertFalse((rx.DATA / OTHER / A).exists())
        self.assertFalse((rx.DATA / ME / A).exists())
        status, receipt = self.put(path=route, login=ME, expected_login=login)
        self.assertEqual((status, receipt["login"], receipt["install"]), (200, ME, A))
        self.assertEqual((rx.DATA / ME / A / f"{TODAY}.json").read_bytes(), SAMPLE)

    def test_two_installs_under_one_login_are_separate(self):
        one_fast = variant(sessions=json.loads(SAMPLE)["sessions"][:1])
        self.assertEqual(self.put()[0], 200)
        self.assertEqual(self.put(one_fast, install=B)[0], 200)
        self.assertEqual((rx.DATA / ME / A / f"{TODAY}.json").read_bytes(), SAMPLE)
        self.assertEqual((rx.DATA / ME / B / f"{TODAY}.json").read_bytes(), one_fast)
        self.assertEqual(sorted(i["id"] for i in self.installs()), [A, B])

    def test_logins_cant_read_each_other(self):
        (rx.DATA / OTHER).mkdir()
        self.put()
        self.assertEqual(self.call("GET", f"/v1/backup/{A}/{TODAY}", login=OTHER)[0], 404)
        self.assertEqual(self.installs(OTHER), [])

    def test_install_is_bound_to_its_first_login(self):
        (rx.DATA / OTHER).mkdir()
        self.put()
        status, reply = self.put(login=OTHER)
        self.assertEqual((status, reply), (409, {"error": "wrong_login", "boundTo": ME, "login": OTHER}))
        self.assertFalse((rx.DATA / OTHER / A).exists())
        self.assertEqual(self.put(login=OTHER, path="/v1/backup?sandbox=1")[0], 200)  # sandbox never binds

    def test_rejects_bad_uploads(self):
        rows = json.loads(SAMPLE)
        cases = [
            (b"{not json", {}, 400, "bad_json"),
            (b'{"schemaVersion": "3"}', {}, 400, "bad_schema"),
            (b"[]", {}, 400, "bad_schema"),
            (b'{"schemaVersion": 3, "weights": []}', {}, 400, "bad_body"),
            (variant(sessions={}), {}, 400, "bad_body"),
            (variant(sessions=[{"planId": "16_8"}]), {}, 400, "bad_body"),
            (variant(weights=[{**rows["weights"][0], "weightKg": "81"}]), {}, 400, "bad_body"),
            (variant(sessions=[], weights=[]), {}, 422, "empty"),
            (SAMPLE, {"install": None}, 400, "bad_install"),
            (SAMPLE, {"install": A.upper()}, 400, "bad_install"),
            (SAMPLE, {"install": "../" + A[3:]}, 400, "bad_install"),
            (SAMPLE, {"install": A + "0"}, 400, "bad_install"),
        ]
        for body, kw, code, error in cases:
            self.assertEqual(self.put(body, **kw), (code, {"error": error}), (body[:40], kw))
        for headers, code in [({}, 411), ({"Content-Length": str(rx.MAX_BYTES + 1)}, 413)]:
            c = http.client.HTTPConnection("127.0.0.1", self.server.server_port, timeout=5)
            c.putrequest("PUT", "/v1/backup")
            for k, v in {"Tailscale-User-Login": ME, "X-Daybook-Install": A, **headers}.items():
                c.putheader(k, v)
            c.endheaders()  # body never sent: the server must answer from the headers alone
            self.assertEqual(c.getresponse().status, code)
        self.assertEqual(os.listdir(rx.DATA / ME), [])

    def test_early_refusals_read_the_body_first(self):
        # Closing with a body unread resets the connection, and tailscale serve could lose the reply.
        big = variant(sessions=json.loads(SAMPLE)["sessions"] * 5000)
        self.assertEqual(self.put(big, login="guest@example.com"), (403, {"error": "not_enrolled", "login": "guest@example.com"}))
        self.assertEqual(self.put(big, install="nope"), (400, {"error": "bad_install"}))

    def test_storage_error_is_507(self):
        (rx.DATA / ME / A).write_text("not a folder")
        self.assertEqual(self.put(), (507, {"error": "server_storage"}))

    def test_sandbox_uploads_are_never_listed(self):
        self.assertEqual(self.put(path="/v1/backup?sandbox=1")[0], 200)
        self.assertEqual((rx.DATA / ME / "sandbox" / A / f"{TODAY}.json").read_bytes(), SAMPLE)
        self.assertEqual(self.installs(), [])
        self.assertEqual(self.call("GET", f"/v1/backup/{A}/{TODAY}")[0], 404)

    def test_keeps_the_earlier_copy_only_when_entries_drop(self):
        doc = json.loads(SAMPLE)
        more = variant(weights=doc["weights"] + [{**doc["weights"][0], "recordedEpochMillis": 1790100000000}])
        ended = json.loads(more)
        ended["sessions"][1]["endEpochMillis"] = ended["sessions"][1]["startEpochMillis"] + 3_600_000
        ended = json.dumps(ended).encode()
        for body in [SAMPLE, more, ended]:  # adding a weigh-in, then ending the running fast
            self.assertEqual(self.put(body)[0], 200)
        self.assertEqual(os.listdir(rx.DATA / ME / A), [f"{TODAY}.json"])
        self.assertEqual(self.put(SAMPLE)[0], 200)  # drops a weigh-in
        names = [b["name"] for b in self.installs()[0]["backups"]]
        self.assertEqual((len(names), names[0]), (2, TODAY))
        self.assertRegex(names[1], rf"^{TODAY}-\d{{6}}$")
        self.assertEqual((rx.DATA / ME / A / f"{names[1]}.json").read_bytes(), ended)
        self.assertEqual((rx.DATA / ME / A / f"{TODAY}.json").read_bytes(), SAMPLE)

    def test_v4_uploads_list_their_mood_entries(self):
        self.assertEqual(self.put(SAMPLE4)[0], 200)
        self.assertEqual(self.put(SAMPLE, install=B)[0], 200)
        keys = ("sessions", "weights", "moodEntries", "activities", "groups")
        counts = {i["id"]: {k: i["backups"][0][k] for k in keys} for i in self.installs()}
        self.assertEqual(counts, {A: dict(sessions=2, weights=1, moodEntries=7, activities=9, groups=3),
                                  B: dict(sessions=2, weights=1, moodEntries=0, activities=0, groups=0)})
        self.assertEqual((rx.DATA / ME / A / f"{TODAY}.json").read_bytes(), SAMPLE4)

    def test_mood_body_checks_and_the_empty_rule(self):
        mood = json.loads(SAMPLE4)["mood"]
        self.assertEqual(self.put(variant(schemaVersion=4))[0], 200)  # a v4 body with no mood
        self.assertEqual(self.put(variant(SAMPLE4, sessions=[], weights=[]), install=B)[0], 200)  # mood entries only
        bad = [
            variant(SAMPLE4, mood=None), variant(SAMPLE4, mood=[]), variant(SAMPLE4, mood={"moods": mood["moods"]}),
            mood_variant(entries={}), mood_variant(entries=[{"date": "2026-10-11"}]), mood_variant(entries=[{"uid": 7}]),
            mood_variant(entries=["e1"]), mood_variant(groups=[{"name": "Hobbies"}]), mood_variant(activities={}),
        ]
        for body in bad:
            self.assertEqual(self.put(body), (400, {"error": "bad_body"}), body[-120:])
        empty = variant(SAMPLE4, sessions=[], weights=[], mood={**mood, "entries": []})
        self.assertEqual(self.put(empty), (422, {"error": "empty"}))  # definitions alone aren't a backup

    def test_mood_drops_keep_the_earlier_copy_and_edits_dont(self):
        mood = json.loads(SAMPLE4)["mood"]
        entries, activities, groups = mood["entries"], mood["activities"], mood["groups"]
        edited = mood_variant(entries=[{**entries[0], "noteHtml": "Changed.", "updatedEpochMillis": 1791234600000}] + entries[1:])
        for body in [SAMPLE4, edited, mood_variant(entries=entries + [{**entries[0], "uid": "enew2kq7mzzz"}])]:
            self.assertEqual(self.put(body)[0], 200)
        self.assertEqual(os.listdir(rx.DATA / ME / A), [f"{TODAY}.json"])  # an edit and an addition keep no copy
        # Deleting an entry; deleting an activity; an activity's uid turning up as a group's (kinds are kept apart):
        # each keeps the file before it.
        seconds = iter(range(60))
        rx.datetime = type("Clock", (), {"now": staticmethod(lambda: datetime(2026, 10, 11, 12, 0, next(seconds)))})
        self.addCleanup(setattr, rx, "datetime", datetime)
        for n, body in enumerate([
            mood_variant(entries=entries[1:]),
            mood_variant(entries=entries[1:], activities=activities[1:]),
            mood_variant(entries=entries[1:], activities=activities[2:], groups=groups + [{**groups[0], "uid": activities[1]["uid"]}]),
        ], start=2):
            self.assertEqual(self.put(body)[0], 200)
            self.assertEqual(len(os.listdir(rx.DATA / ME / A)), n, n)

    def test_listing_order_counts_and_cap(self):
        d = rx.DATA / ME / A
        d.mkdir()
        for n in ["2026-09-01", "2026-09-02-101010", "2026-09-02"]:
            (d / f"{n}.json").write_bytes(SAMPLE)
        (d / "2026-09-03.json").write_text("not json")  # a hand-copied file lists as empty
        (d / "notes.txt").write_text("x")
        (d / ".tmp-abc").write_bytes(SAMPLE)
        [install] = self.installs()
        self.assertEqual([(b["name"], b["sessions"]) for b in install["backups"]],
                         [("2026-09-03", 0), ("2026-09-02", 2), ("2026-09-02-101010", 2), ("2026-09-01", 2)])
        self.assertEqual(install["first"], "2026-09-01")
        for n in range(1, 70):
            (d / f"2026-07-{n // 2 + 1:02d}-{n:06d}.json").write_bytes(SAMPLE)
        [install] = self.installs()
        self.assertEqual((len(install["backups"]), install["first"]), (rx.LIST_MAX, "2026-07-01"))

    def test_archive_moves_a_file_from_elsewhere_once_and_never_deletes(self):
        elsewhere = variant(SAMPLE4, device="From Usman", platform=None)
        d = rx.DATA / ME / B
        d.mkdir()
        (d / "2026-09-29.json").write_bytes(elsewhere)
        self.put()  # this phone's own install, A
        self.assertEqual(sorted(i["id"] for i in self.installs()), [A, B])
        status, body, _ = self.call("POST", f"/v1/archive/{B}")
        self.assertEqual((status, json.loads(body)), (200, {"install": B, "moved": True}))
        self.assertFalse(d.exists())
        self.assertEqual((rx.IMPORTED / ME / B / "2026-09-29.json").read_bytes(), elsewhere)
        self.assertEqual([i["id"] for i in self.installs()], [A])
        status, body, _ = self.call("POST", f"/v1/archive/{B}")  # asking again changes nothing
        self.assertEqual((status, json.loads(body)), (200, {"install": B, "moved": False}))
        self.assertEqual(os.listdir(rx.IMPORTED / ME), [B])
        # Another login is told nothing about it: the archive is filed under the login it came from.
        (rx.DATA / OTHER).mkdir()
        self.assertEqual(self.call("POST", f"/v1/archive/{B}", login=OTHER)[0], 404)

    def test_archive_refuses_phones_other_logins_sandbox_and_non_uuids(self):
        (rx.DATA / OTHER).mkdir()
        phone = rx.DATA / ME / A
        phone.mkdir()
        (phone / "2026-09-01.json").write_bytes(variant(platform=None))  # one file without a platform isn't enough
        (phone / "2026-09-02.json").write_bytes(SAMPLE)
        unreadable = rx.DATA / ME / B
        unreadable.mkdir()
        (unreadable / "2026-09-01.json").write_text("not json")
        theirs = rx.DATA / OTHER / "3c9d8e7f-2a1b-4c3d-9e8f-7a6b5c4d3e20"
        theirs.mkdir()
        (theirs / "2026-09-01.json").write_bytes(variant(platform=None))
        cases = [
            (f"/v1/archive/{A}", {}, 409, {"error": "phone_install"}),
            (f"/v1/archive/{B}", {}, 409, {"error": "phone_install"}),
            (f"/v1/archive/{theirs.name}", {}, 404, {"error": "not_found"}),
            (f"/v1/archive/{B}?sandbox=1", {}, 403, {"error": "sandbox"}),
            ("/v1/archive/sandbox", {}, 400, {"error": "bad_install"}),
            (f"/v1/archive/{A.upper()}", {}, 400, {"error": "bad_install"}),
            ("/v1/archive/..", {}, 400, {"error": "bad_install"}),
            (f"/v1/archive/sandbox/{A}", {}, 404, {"error": "not_found"}),
            (f"/v1/archive/{A}", {"login": None}, 401, {"error": "no_identity"}),
            (f"/v1/archive/{A}", {"login": "guest@example.com"}, 403, {"error": "not_enrolled", "login": "guest@example.com"}),
        ]
        for path, kw, code, reply in cases:
            status, body, _ = self.call("POST", path, **kw)
            self.assertEqual((status, json.loads(body)), (code, reply), path)
        self.assertEqual(sorted(os.listdir(phone)), ["2026-09-01.json", "2026-09-02.json"])
        self.assertTrue(unreadable.is_dir() and theirs.is_dir())
        self.assertFalse(rx.IMPORTED.exists())

    def test_archive_never_replaces_an_earlier_one(self):
        d = rx.DATA / ME / B
        d.mkdir()
        (d / "2026-09-29.json").write_bytes(variant(platform=None))
        (rx.IMPORTED / ME / B).mkdir(parents=True)
        (rx.IMPORTED / ME / B / "2026-09-01.json").write_bytes(SAMPLE)
        self.assertEqual(self.call("POST", f"/v1/archive/{B}")[0], 409)
        self.assertEqual(os.listdir(d), ["2026-09-29.json"])
        self.assertEqual(os.listdir(rx.IMPORTED / ME / B), ["2026-09-01.json"])


if __name__ == "__main__":
    unittest.main()
