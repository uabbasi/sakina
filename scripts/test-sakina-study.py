"""Run with python3 scripts/test-sakina-study.py. Synthetic records and loopback only."""
import contextlib
import copy
import http.client
import importlib.util
import io
import json
from pathlib import Path
import tempfile
import threading
import unittest
import uuid

spec = importlib.util.spec_from_file_location("study", Path(__file__).with_name("sakina-study.py"))
study = importlib.util.module_from_spec(spec)
spec.loader.exec_module(study)


def sample(day=0, seconds=0):
    return {
        "version": 1, "pilot_id": str(uuid.uuid4()), "revision": 1,
        "through_days": day, "through_seconds": seconds,
        "returned_day_1": False, "returned_day_7": False,
        "last": "welcome",
        "steps": {"welcome": {"first": "5s", "count": 1, "dwell": None}},
    }


def mark(report, event, first="5s", count=1, dwell=None):
    report["steps"][event] = {"first": first, "count": count, "dwell": dwell}
    report["revision"] += count
    report["last"] = event


def payload(report):
    return json.dumps(report).encode()


class Pilot(unittest.TestCase):
    def test_deadlines_use_only_observed_participants_and_keep_last_steps(self):
        early = sample()
        mark(early, "first_use")
        stalled = sample(0, 30)
        mark(stalled, "connect", "30s", 2, "15s")
        mark(stalled, "retry", "30s", 3)
        saved = sample(0, 900)
        mark(saved, "quick_start", "5s")
        mark(saved, "first_use", "30s")
        mark(saved, "graph_review", "60s")
        mark(saved, "graph_saved", "120s")
        mark(saved, "setup_complete", "300s")
        mark(saved, "graph_opened", "900s")
        late = sample(0, 900)
        mark(late, "first_use", "60s")
        mark(late, "setup_complete", "600s")
        mark(late, "follow_up", "900s")
        reports = [early, stalled, saved, late]
        result = study.analyze(reports)
        self.assertEqual(result["reports"], 4)
        h = result["milestones"]
        self.assertEqual((h["30s"]["reached"], h["30s"]["eligible"], h["30s"]["pending"]), (1, 3, 1))
        self.assertEqual((h["300s"]["reached"], h["300s"]["eligible"]), (1, 2))
        self.assertEqual((h["900s"]["reached"], h["900s"]["eligible"]), (2, 2))
        self.assertEqual(h["30s"]["actions"]["connect"], 1)
        self.assertEqual(h["300s"]["actions"]["graph_review"], 1)
        self.assertEqual(study.parse(payload(saved)), saved)
        self.assertEqual(result["actions"]["retry"]["count"], 3)
        self.assertEqual(result["actions"]["connect"]["dwell"], {"15s": 1})
        self.assertEqual(result["last_before_completion"]["retry"], 1)
        for data in reports:
            self.assertNotIn(data["pilot_id"], json.dumps(result))

    def test_first_window_measures_exploration_without_requiring_personal_content(self):
        reports = []
        for action in ("look_preview", "sample_opened", "connect", "first_use", "skip"):
            report = sample(0, 30)
            mark(report, action, "15s")
            reports.append(study.parse(payload(report)))
        window = study.analyze(reports)["milestones"]["30s"]
        self.assertEqual(window["observed_hits"], 3)
        self.assertEqual(window["known_misses"], 2)
        self.assertEqual(window["observed_actions"]["first_use"], 1)

    def test_day_one_and_day_seven_exclude_immature_windows(self):
        day_one = sample(2, 900)
        mark(day_one, "first_use", "under_24h", count=2)
        day_one["returned_day_1"] = True
        early = sample(1, 900)
        mark(early, "first_use", "5s")
        late = sample(8, 900)
        mark(late, "graph_saved", "300s")
        mark(late, "follow_up", "24h_or_later")
        late["returned_day_7"] = True
        no_use = sample(8, 900)
        r = study.analyze([day_one, early, late, no_use])
        self.assertEqual(r["day_1"], {"eligible": 2, "returned": 1, "pending": 1,
                                      "observed_hits": 1, "known_misses": 1, "unknown": 1})
        self.assertEqual(r["day_7"], {"eligible": 1, "returned": 1, "pending": 2,
                                      "observed_hits": 1, "known_misses": 0, "unknown": 2})

    def test_early_hits_are_observed_without_changing_full_window_statistics(self):
        hit = sample()
        for event in ("look_preview", "first_use", "source_review", "setup_complete", "follow_up"):
            mark(hit, event, "15s")
        self.assertEqual(study.parse(payload(hit)), hit)
        result = study.analyze([hit, sample(), sample(0, 900)])
        for when in ("30s", "300s", "900s"):
            window = result["milestones"][when]
            self.assertEqual((window["eligible"], window["reached"], window["pending"]), (1, 0, 2))
            self.assertEqual((window["observed_hits"], window["known_misses"], window["unknown"]), (1, 1, 1))
            self.assertEqual(window["actions"]["source_review"], 0)
            self.assertEqual(window["observed_actions"]["source_review"], 1)

    def test_short_return_reports_count_actual_returns_as_known(self):
        hit = sample(1, 900)
        mark(hit, "first_use", count=2)
        hit["returned_day_1"] = True
        completed = sample(8, 900)
        mark(completed, "graph_saved")
        waiting = sample()
        mark(waiting, "first_use")
        r = study.analyze([hit, completed, waiting, sample()])["day_1"]
        self.assertEqual(r, {"eligible": 1, "returned": 0, "pending": 2,
                             "observed_hits": 1, "known_misses": 1, "unknown": 1})
        hit["through_days"] = 7
        mark(hit, "follow_up", "24h_or_later")
        hit["returned_day_7"] = True
        self.assertEqual(study.parse(payload(hit)), hit)
        self.assertEqual(study.analyze([hit, completed, waiting])["day_7"], r)

    def test_a_skip_is_separate_from_an_unfinished_setup_even_after_completion(self):
        skipped = sample()
        mark(skipped, "skip")
        completed_then_skipped = sample()
        mark(completed_then_skipped, "setup_complete")
        mark(completed_then_skipped, "skip")
        mark(completed_then_skipped, "sample_opened")
        completed = sample()
        mark(completed, "setup_complete")
        incomplete = sample()
        mark(incomplete, "source_review")
        result = study.analyze([completed, incomplete, skipped, completed_then_skipped])
        self.assertEqual(result["setup"], {"skipped": 2, "completed": 1, "incomplete": 1})
        self.assertEqual(result["last_before_completion"], {"source_review": 1})
        self.assertEqual(result["milestones"]["30s"]["observed_hits"], 1)

    def test_allowlist_rejects_arbitrary_fields_and_impossible_values(self):
        clean = sample()
        self.assertEqual(study.parse(payload(clean)), clean)
        for field, value in (
            ("name", "PRIVATE"), ("pilot_id", "../../PRIVATE"),
            ("steps", {"mail": {"first": "5s", "count": 1, "dwell": None}}),
            ("through_days", 1), ("through_seconds", -1), ("last", "PRIVATE"),
            ("returned_day_1", True), ("version", True), ("revision", 0),
        ):
            with self.assertRaises(ValueError):
                study.parse(payload(clean | {field: value}))
        for key, value in [("message", "PRIVATE"), ("dwell", "12:31"), ("count", 256),
                           ("first", "900s"), ("count", True), ("first", "30s")]:
            bad = copy.deepcopy(clean)
            bad["steps"]["welcome"][key] = value
            with self.assertRaises(ValueError):
                study.parse(payload(bad))
        for raw in [b"[", b'"PRIVATE"', b" " * 8193, b"[" * 3000, b'{"version": 1,' + payload(clean)[1:]]:
            with self.assertRaises(ValueError):
                study.parse(raw)

    def test_analyzer_deduplicates_manual_files_and_rejects_conflicts(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            older = sample()
            newer = copy.deepcopy(older)
            mark(newer, "connect")
            for i, r in enumerate([newer, older, older]):
                (root / f"{i}.json").write_bytes(payload(r))
            values = study.collect([root, root / "0.json"])
            self.assertEqual(values, [newer])
            (root / "other.json").write_bytes(payload(newer | {"last": "welcome"}))
            with self.assertRaises(ValueError):
                study.collect([root])
            link = root / "link.json"
            link.symlink_to(root / "0.json")
            with self.assertRaises(ValueError):
                study.collect([link])

    def test_receiver_ignores_unsafe_directories_and_preserves_other_files(self):
        with tempfile.TemporaryDirectory() as tmp:
            directory = Path(tmp)
            folder = directory / "private"
            folder.mkdir(mode=0o700)
            link = directory / "link"
            link.symlink_to(folder)
            with self.assertRaises(ValueError):
                study.server(link, 0)
            folder.chmod(0o755)
            with self.assertRaises(ValueError):
                study.server(folder, 0)
            folder.chmod(0o700)
            report = sample()
            original = directory / "unrelated"
            original.write_bytes(b"other data")
            (folder / (report["pilot_id"] + "-1.json")).symlink_to(original)
            with self.assertRaises(ValueError):
                study.receive(folder, report)
            self.assertEqual(original.read_bytes(), b"other data")

    def test_receiver_is_loopback_bounded_validating_and_idempotent(self):
        with tempfile.TemporaryDirectory() as tmp, contextlib.redirect_stderr(io.StringIO()) as log:
            root = Path(tmp) / "pilot"
            with study.server(root, 0) as api:
                self.assertEqual(api.server_address[0], "127.0.0.1")
                t = threading.Thread(target=api.serve_forever, kwargs={"poll_interval": .01}, daemon=True)
                t.start()

                def post(body, path="/v1/study", **headers):
                    c = http.client.HTTPConnection(*api.server_address, timeout=2)
                    try:
                        c.request("POST", path, body, {"Content-Type": "application/json"} | headers)
                        response = c.getresponse()
                        self.assertEqual(response.read(), b"")
                        return response.status
                    finally:
                        c.close()

                try:
                    good = sample()
                    raw = payload(good)
                    self.assertEqual(post(b"x" * 8193), 413)
                    self.assertEqual(post(raw, "/v1/study?PRIVATE"), 404)
                    self.assertEqual(post(raw, Origin="https://example.org"), 403)
                    self.assertEqual(post(raw, **{"Content-Type": "text/plain"}), 415)
                    self.assertEqual(post(payload(good | {"private": "PRIVATE"})), 400)
                    self.assertEqual(list(root.iterdir()), [])
                    self.assertEqual(post(raw), 204)
                    self.assertEqual(post(json.dumps(good, indent=2).encode()), 204)
                    self.assertEqual(len(list(root.iterdir())), 1)
                    self.assertEqual(post(payload(good | {"through_seconds": 30})), 409)
                    mark(good, "quick_start")
                    self.assertEqual(post(payload(good)), 204)
                    self.assertEqual(study.collect([root]), [good])
                    for p in root.iterdir():
                        self.assertEqual(p.stat().st_mode & 0o077, 0)
                    self.assertEqual(log.getvalue(), "")
                finally:
                    api.shutdown()
                    t.join(2)


if __name__ == "__main__":
    unittest.main()
