"""Check iPhone preview packaging constraints without Xcode or a personal device."""

from datetime import datetime
import hashlib
import plistlib
from unittest.mock import patch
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
            "NSContactsUsageDescription": "Review selected contact details.",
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
        (self.app / "PrivacyInfo.xcprivacy").write_bytes(Path(bundle.__file__).with_name("PrivacyInfo.xcprivacy").read_bytes())

    def verify(self):
        (self.app / "Info.plist").write_bytes(plistlib.dumps(self.info))
        bundle.verify(self.app)

    def test_preview_has_a_separate_identity(self):
        self.verify()
        self.info["CFBundleIdentifier"] = "org.sakina.workspace.iphone"
        with self.assertRaises(ValueError):
            self.verify()

    @patch.dict("os.environ", SDKROOT="/mac", MACOSX_DEPLOYMENT_TARGET="14.0")
    @patch("bundle.subprocess.check_output", return_value="/mobile\n")
    def test_build_uses_sdk_for_selected_destination(self, output):
        for mode, sdk in (("sim", "iphonesimulator"), ("device", "iphoneos")):
            env = bundle.build_environment(mode)
            output.assert_called_with(["xcrun", "--sdk", sdk, "--show-sdk-path"], text=True)
            self.assertEqual(env["SDKROOT"], "/mobile")
            self.assertNotIn("MACOSX_DEPLOYMENT_TARGET", env)

    def test_startup_requires_rune_scene_delegate(self):
        self.info["UIApplicationSceneManifest"] = {}
        with self.assertRaises(ValueError):
            self.verify()

    def test_usage_descriptions_are_required_before_signing(self):
        for key in bundle.USAGE:
            previous = self.info.pop(key)
            with self.assertRaises(ValueError):
                self.verify()
            self.info[key] = previous

    def test_packaging_supplies_usage_strings_and_icons(self):
        self.info = bundle.info()
        self.verify()
        self.assertIn("AppIcon60x60", self.info["CFBundleIcons"]["CFBundlePrimaryIcon"]["CFBundleIconFiles"])
        self.assertIn("AppIcon76x76", self.info["CFBundleIcons~ipad"]["CFBundlePrimaryIcon"]["CFBundleIconFiles"])

    def test_rejects_missing_container_or_picker_reasons(self):
        path = self.app / "PrivacyInfo.xcprivacy"
        privacy = plistlib.loads(path.read_bytes())
        for reasons in (["C617.1"], ["3B52.1"], []):
            privacy["NSPrivacyAccessedAPITypes"][0]["NSPrivacyAccessedAPITypeReasons"] = reasons
            path.write_bytes(plistlib.dumps(privacy))
            with self.assertRaises(ValueError):
                self.verify()

    def test_requires_a_runnable_executable(self):
        (self.app / "sakina-app").chmod(0o644)
        with self.assertRaises(ValueError):
            self.verify()

    def test_rejects_mismatched_deployment_target(self):
        self.info["MinimumOSVersion"] = "15.0"
        with self.assertRaises(ValueError):
            self.verify()


class DeviceWidgetTests(unittest.TestCase):
    def setUp(self):
        self.cert = hashlib.sha1(b"mock certificate").hexdigest().upper()
        self.claims = {
            "application-identifier": "ABCDEFGHIJ." + bundle.BUNDLE,
            "com.apple.developer.team-identifier": "ABCDEFGHIJ",
            "com.apple.security.application-groups": ["group.org.sakina.rune.daybook"],
            "get-task-allow": True,
        }
        self.profile = {
            "Entitlements": dict(self.claims),
            "TeamIdentifier": ["ABCDEFGHIJ"],
            "ApplicationIdentifierPrefix": ["ABCDEFGHIJ"],
            "DeveloperCertificates": [b"mock certificate"],
            "Platform": ["iOS"],
            "ProvisionedDevices": ["mock-device"],
            "ExpirationDate": datetime(2099, 1, 1),
        }

    def check(self):
        return bundle.validate_profile(self.profile, self.claims, bundle.BUNDLE, self.cert)

    def test_valid_development_profile(self):
        self.assertEqual(self.check(), ("ABCDEFGHIJ", {"mock-device"}))

    def test_rejects_wrong_profile_or_signing_key(self):
        for field, bad in [
            ("DeveloperCertificates", [b"different"]),
            ("TeamIdentifier", ["OTHERTEAMX"]),
            ("ApplicationIdentifierPrefix", ["OTHERTEAMX"]),
            ("Platform", ["macOS"]),
            ("ProvisionedDevices", []),
            ("ExpirationDate", datetime(2001, 1, 1)),
        ]:
            with self.subTest(field=field), patch.dict(self.profile, {field: bad}):
                with self.assertRaises(ValueError):
                    self.check()

    def test_rejects_overbroad_or_mismatched_permissions_on_either_side(self):
        for claims in (self.claims, self.profile["Entitlements"]):
            for field, bad in [
                ("application-identifier", "ABCDEFGHIJ.*"),
                ("application-identifier", "ABCDEFGHIJ." + bundle.BUNDLE + ".timer"),
                ("com.apple.security.application-groups", ["group.org.sakina.daybook"]),
                ("com.apple.developer.team-identifier", "OTHERTEAMX"),
                ("get-task-allow", False),
            ]:
                with self.subTest(field=field), patch.dict(claims, {field: bad}):
                    with self.assertRaises(ValueError):
                        self.check()
        self.claims["keychain-access-groups"] = ["*"]
        with self.assertRaises(ValueError):
            self.check()

    def test_unsigned_and_existing_paths_remain_distinct(self):
        self.assertFalse(bundle.arguments(["device"]).widget)
        self.assertTrue(bundle.arguments(["device", "--widget"]).widget)
        host = ["device", "--sign", "Test", "--profile", "host", "--entitlements", "host.plist"]
        self.assertFalse(bundle.arguments(host).widget)
        for args in [["sim", "--widget"], host + ["--widget"],
                     ["device", "--widget", "--widget-profile", "bad"]]:
            with self.assertRaises(SystemExit), patch("sys.stderr"):
                bundle.arguments(args)

    def test_extension_cannot_swap_platform_or_original_identity(self):
        with TemporaryDirectory() as root:
            app = Path(root)
            (app / "Info.plist").write_bytes(plistlib.dumps(bundle.info()))
            ext = app / "PlugIns" / "DaybookWidget-iPhone.appex"
            ext.mkdir(parents=True)
            executable = ext / "DaybookWidget-iPhone"
            executable.touch(mode=0o755)
            info = {
                **bundle.info(),
                "CFBundleExecutable": executable.name,
                "CFBundleIdentifier": bundle.BUNDLE + ".timer",
                "CFBundleSupportedPlatforms": ["iPhoneOS"],
                "NSExtension": {"NSExtensionPointIdentifier": "com.apple.widgetkit-extension"},
            }
            (ext / "Info.plist").write_bytes(plistlib.dumps(info))
            self.assertEqual(bundle.verify_widget(app, "device"), ext)
            with self.assertRaises(ValueError):
                bundle.verify_widget(app, "sim")
            info["CFBundleIdentifier"] = "org.sakina.workspace.iphone.timer"
            (ext / "Info.plist").write_bytes(plistlib.dumps(info))
            with self.assertRaises(ValueError):
                bundle.verify_widget(app, "device")

    @patch("bundle.subprocess.run")
    @patch("bundle.subprocess.check_output")
    def test_signature_entitlements_must_match(self, command, run):
        with TemporaryDirectory() as root:
            path = Path(root)
            command.return_value = plistlib.dumps({})
            with self.assertRaises(ValueError):
                bundle.sign_bundle(path, self.cert, b"profile", self.claims)
            self.assertEqual((path / "embedded.mobileprovision").read_bytes(), b"profile")
            self.assertIn("--verify", run.call_args.args[0])
            self.assertIn("--xml", command.call_args.args[0])

    @patch("bundle.subprocess.check_output")
    def test_signing_order_and_shared_device(self, command):
        widget_claims = dict(self.claims)
        widget_claims["application-identifier"] += ".timer"
        widget_profile = dict(self.profile, Entitlements=widget_claims)
        with TemporaryDirectory() as root:
            app = Path(root)
            ext = app / "PlugIns" / "DaybookWidget-iPhone.appex"
            ext.mkdir(parents=True)
            for name, props in [("host", self.profile), ("widget", widget_profile),
                                ("host.plist", self.claims), ("widget.plist", widget_claims)]:
                (app / name).write_bytes(plistlib.dumps(props))
            opts = bundle.arguments(["device", "--widget", "--sign", self.cert,
                "--profile", str(app / "host"), "--entitlements", str(app / "host.plist"),
                "--widget-profile", str(app / "widget"), "--widget-entitlements", str(app / "widget.plist")])
            command.side_effect = lambda cmd, **kw: kw["input"]
            with patch("bundle.sign_bundle") as sign:
                bundle.sign_pair(app, ext, opts)
                self.assertEqual([call.args[0] for call in sign.call_args_list], [ext, app])
                sign.reset_mock()
                for key, value in [("ProvisionedDevices", ["other"]), ("DeveloperCertificates", [])]:
                    with patch.dict(widget_profile, {key: value}):
                        (app / "widget").write_bytes(plistlib.dumps(widget_profile))
                        with self.assertRaises(ValueError):
                            bundle.sign_pair(app, ext, opts)
                        sign.assert_not_called()


if __name__ == "__main__":
    unittest.main()
