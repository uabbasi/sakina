"""Check iPhone preview packaging constraints without Xcode or a personal device."""

import plistlib
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

import bundle


class BundleTests(unittest.TestCase):
    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.app = Path(temp.name)
        self.info = {
            "CFBundleExecutable": "sakina-app",
            "CFBundleIdentifier": "org.sakina.workspace.iphone.rune",
            "MinimumOSVersion": "17.0",
            "NSCalendarsFullAccessUsageDescription": "Read today's events.",
            "NSRemindersFullAccessUsageDescription": "Read one selected list.",
            "UIApplicationSceneManifest": {
                "UISceneConfigurations": {
                    "UIWindowSceneSessionRoleApplication": [
                        {"UISceneDelegateClassName": "RuneIosSceneDelegate"}
                    ]
                }
            },
        }
        (self.app / "sakina-app").write_bytes(b"example")
        (self.app / "sakina-app").chmod(0o755)
        (self.app / "AppIcon60x60@3x.png").write_bytes(b"icon")
        (self.app / "PrivacyInfo.xcprivacy").write_bytes(plistlib.dumps({"NSPrivacyTracking": False}))

    def verify(self):
        (self.app / "Info.plist").write_bytes(plistlib.dumps(self.info))
        bundle.verify(self.app)

    def test_preview_has_a_separate_identity(self):
        self.verify()
        self.info["CFBundleIdentifier"] = "org.sakina.workspace.iphone"
        with self.assertRaises(ValueError):
            self.verify()

    def test_startup_requires_rune_scene_delegate(self):
        self.info["UIApplicationSceneManifest"] = {}
        with self.assertRaises(ValueError):
            self.verify()

    def test_usage_descriptions_are_required_before_signing(self):
        for key in ("NSCalendarsFullAccessUsageDescription", "NSRemindersFullAccessUsageDescription"):
            previous = self.info.pop(key)
            with self.assertRaises(ValueError):
                self.verify()
            self.info[key] = previous

    def test_packaging_supplies_usage_strings_and_icons(self):
        self.info = bundle.info()
        self.verify()
        self.assertIn("AppIcon60x60", self.info["CFBundleIcons"]["CFBundlePrimaryIcon"]["CFBundleIconFiles"])
        self.assertIn("AppIcon76x76", self.info["CFBundleIcons~ipad"]["CFBundlePrimaryIcon"]["CFBundleIconFiles"])

    def test_requires_a_runnable_executable(self):
        (self.app / "sakina-app").chmod(0o644)
        with self.assertRaises(ValueError):
            self.verify()

    def test_rejects_mismatched_deployment_target(self):
        self.info["MinimumOSVersion"] = "15.0"
        with self.assertRaises(ValueError):
            self.verify()


if __name__ == "__main__":
    unittest.main()
