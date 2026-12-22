import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


class GoogleClientTests(unittest.TestCase):
    def test_only_installed_identifiers_are_packaged(self):
        valid = {"client_id": "test-1.apps.googleusercontent.com", "client_secret": "example_only"}
        with tempfile.TemporaryDirectory() as tmp:
            src, dest = Path(tmp) / "client.json", Path(tmp) / "SakinaGoogleClient.json"
            def run(value):
                src.write_text(json.dumps(value))
                proc = subprocess.run([sys.executable, Path(__file__).with_name("embed-google-client.py"), src, dest],
                                      capture_output=True)
                self.assertNotIn(b"example_only", proc.stdout + proc.stderr)
                return proc.returncode
            for record in ({"web": valid}, {"installed": None}, {"installed": valid, "type": "service_account"},
                           {"installed": {**valid, "client_id": ".apps.googleusercontent.com"}},
                           {"installed": {**valid, "client_secret": "bad\nvalue"}},
                           {"installed": {**valid, "data": "x" * 65536}}):
                self.assertNotEqual(run(record), 0)
                self.assertFalse(dest.exists())
            self.assertEqual(run({"installed": {**valid, "refresh_token": "never", "auth_uri": "bad"}}), 0)
            self.assertEqual(json.loads(dest.read_text()), {"installed": valid})
            self.assertNotEqual(run({"installed": valid}), 0)


if __name__ == "__main__":
    unittest.main()
