"""Build a separate Sakina preview using the iOS bundler from Cargo's Rune pin."""

import argparse
from datetime import datetime, timezone
import hashlib
import re
from tempfile import TemporaryDirectory
import json
import os
from pathlib import Path
import platform
import plistlib
import subprocess
import sys

BUNDLE = "org.sakina.workspace.iphone.rune"
MINIMUM = "17.0"
WIDGET = BUNDLE + ".timer"
GROUPS = "com.apple.security.application-groups"
GROUP = "group.org.sakina.rune.daybook"
TEAM = "com.apple.developer.team-identifier"
BINARY = "sakina-app"
TARGETS = {"sim": "aarch64-apple-ios-sim", "device": "aarch64-apple-ios"}


USAGE = {
    "NSContactsUsageDescription": "Choose a contact to review, or match recent email addresses and phone numbers to names in the contacts you allow.",
    "NSCalendarsFullAccessUsageDescription": "Show today’s events and, when you choose, check 30 days of invitations to find people you see often.",
    "NSRemindersFullAccessUsageDescription": "Show incomplete reminders from the list you select in your daily plan.",
}


def info():
    """Rune scene and icon declarations plus the permission text required before signing."""
    rotation = [
        "UIInterfaceOrientationPortrait",
        "UIInterfaceOrientationLandscapeLeft",
        "UIInterfaceOrientationLandscapeRight",
    ]
    return {
        "CFBundleDevelopmentRegion": "en",
        "CFBundleURLTypes": [{"CFBundleURLSchemes": ["sakina-rune"]}],
        "CFBundleDisplayName": "Sakina Rune",
        "CFBundleExecutable": BINARY,
        "CFBundleIdentifier": BUNDLE,
        "CFBundleInfoDictionaryVersion": "6.0",
        "CFBundleName": "SakinaRune",
        "CFBundlePackageType": "APPL",
        "CFBundleShortVersionString": "0.70",
        "CFBundleVersion": "1",
        "LSRequiresIPhoneOS": True,
        "MinimumOSVersion": MINIMUM,
        "CADisableMinimumFrameDurationOnPhone": True,
        "UIApplicationSupportsIndirectInputEvents": True,
        "UIApplicationSceneManifest": {
            "UIApplicationSupportsMultipleScenes": False,
            "UISceneConfigurations": {
                "UIWindowSceneSessionRoleApplication": [{
                    "UISceneConfigurationName": "Default Configuration",
                    "UISceneDelegateClassName": "RuneIosSceneDelegate",
                }],
            },
        },
        "UIDeviceFamily": [1, 2],
        "UILaunchScreen": {},
        "UIRequiredDeviceCapabilities": ["arm64", "metal"],
        "UISupportedInterfaceOrientations": rotation,
        "UISupportedInterfaceOrientations~ipad": rotation + ["UIInterfaceOrientationPortraitUpsideDown"],
        "CFBundleIcons": {"CFBundlePrimaryIcon": {"CFBundleIconFiles": ["AppIcon60x60"]}},
        "CFBundleIcons~ipad": {"CFBundlePrimaryIcon": {
            "CFBundleIconFiles": ["AppIcon60x60", "AppIcon76x76", "AppIcon83.5x83.5"],
        }},
        **USAGE,
    }


def verify(app):
    info = plistlib.loads((app / "Info.plist").read_bytes())
    if info.get("CFBundleIdentifier") != BUNDLE:
        raise ValueError("Refusing to install a bundle with a different identity")
    if info.get("MinimumOSVersion") != MINIMUM:
        raise ValueError("iOS deployment target mismatch")
    for key in USAGE:
        if not isinstance(info.get(key), str) or not info[key].strip():
            raise ValueError(f"Missing usage description for {key}")
    scenes = info.get("UIApplicationSceneManifest", {}).get("UISceneConfigurations", {})
    roles = scenes.get("UIWindowSceneSessionRoleApplication", [])
    if not any(role.get("UISceneDelegateClassName") == "RuneIosSceneDelegate" for role in roles):
        raise ValueError("Missing Rune UIKit scene delegate")
    if info.get("CFBundleExecutable") != BINARY or not os.access(app / BINARY, os.X_OK):
        raise ValueError("Missing executable")
    if not (app / "AppIcon60x60@3x.png").is_file():
        raise ValueError("Missing iPhone app icon")
    privacy = plistlib.loads((app / "PrivacyInfo.xcprivacy").read_bytes())
    if privacy.get("NSPrivacyTracking") is not False:
        raise ValueError("Missing non-tracking privacy manifest")
    if not any(
        item.get("NSPrivacyAccessedAPIType") == "NSPrivacyAccessedAPICategoryFileTimestamp"
        and {"C617.1", "3B52.1"} <= set(item.get("NSPrivacyAccessedAPITypeReasons", []))
        for item in privacy.get("NSPrivacyAccessedAPITypes", [])
    ):
        raise ValueError("Declare file metadata access in the sandbox and user-selected folders")


def paths(target):
    metadata = json.loads(subprocess.check_output([
        "cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", target,
    ]))
    rune, = (p for p in metadata["packages"] if p["name"] == "rune")
    script = Path(rune["manifest_path"]).parents[2] / "scripts" / "ios-app"
    if not script.is_file():
        raise ValueError("Missing scripts/ios-app in the pinned Rune source")
    return script, Path(metadata["target_directory"])


def validate_profile(profile, claims, identifier, fingerprint):
    """Require explicit iOS development grants for the two preview IDs."""
    allowed = profile.get("Entitlements", {})
    team = claims.get(TEAM)
    if (not isinstance(team, str) or not re.fullmatch("[A-Z0-9]{10}", team)
            or profile.get("TeamIdentifier") != [team]
            or profile.get("ApplicationIdentifierPrefix") != [team]):
        raise ValueError(f"Wrong team or App ID prefix for {identifier}")
    required = {TEAM: team, "application-identifier": f"{team}.{identifier}", GROUPS: [GROUP]}
    if (any(claims.get(k) != v or allowed.get(k) != v for k, v in required.items())
            or set(claims) - set(required) - {"get-task-allow"}
            or claims.get("get-task-allow", True) is not True
            or allowed.get("get-task-allow") is not True):
        raise ValueError(f"Expected explicit development entitlements for {identifier} and {GROUP}")
    expiry = profile.get("ExpirationDate")
    devices = profile.get("ProvisionedDevices")
    if (not isinstance(expiry, datetime)
            or expiry.replace(tzinfo=timezone.utc) <= datetime.now(timezone.utc)
            or "iOS" not in profile.get("Platform", [])
            or not isinstance(devices, list) or not devices
            or not all(isinstance(d, str) and d for d in devices)):
        raise ValueError(f"Expected a current iOS device profile for {identifier}")
    # codesign accepts the certificate's SHA-1 fingerprint as an unambiguous identity.
    if not any(hashlib.sha1(cert).hexdigest().upper() == fingerprint
               for cert in profile.get("DeveloperCertificates", []) if isinstance(cert, bytes)):
        raise ValueError(f"Signing certificate is missing from the profile for {identifier}")
    return team, set(devices)


def sign_bundle(path, fingerprint, profile, claims):
    if profile is not None:
        (path / "embedded.mobileprovision").write_bytes(profile)
    with TemporaryDirectory() as private:
        grant = Path(private) / "entitlements.plist"
        grant.write_bytes(plistlib.dumps(claims))
        subprocess.run(["codesign", "--force", "--sign", fingerprint,
                        "--entitlements", grant, path], check=True)
    subprocess.run(["codesign", "--verify", "--strict", "--deep", path], check=True)
    actual = subprocess.check_output(["codesign", "-d", "--entitlements", "-", "--xml", path])
    if plistlib.loads(actual) != claims:
        raise ValueError(f"Unexpected signed entitlements on {path.name}")


def sign_pair(app, extension, args):
    fingerprint = args.sign.upper()
    if not re.fullmatch("[0-9A-F]{40}", fingerprint):
        raise ValueError("--widget signing needs the 40-digit development certificate fingerprint")
    # Validate both inputs before using a key, then sign exactly those bytes.
    def prepare(identifier, profile, entitlements):
        data = profile.read_bytes()
        decoded = plistlib.loads(subprocess.check_output(["security", "cms", "-D"], input=data))
        claims = plistlib.loads(entitlements.read_bytes())
        team, devices = validate_profile(decoded, claims, identifier, fingerprint)
        return team, devices, data, claims

    host = prepare(BUNDLE, args.profile, args.entitlements)
    widget = prepare(WIDGET, args.widget_profile, args.widget_entitlements)
    if host[0] != widget[0] or not host[1].intersection(widget[1]):
        raise ValueError("Both profiles must share a team and a provisioned iPhone")
    sign_bundle(extension, fingerprint, widget[2], widget[3])
    sign_bundle(app, fingerprint, host[2], host[3])


def verify_widget(app, mode):
    ext = app / "PlugIns" / "DaybookWidget-iPhone.appex"
    metadata = plistlib.loads((ext / "Info.plist").read_bytes())
    host = plistlib.loads((app / "Info.plist").read_bytes())
    platform_name = "iPhoneSimulator" if mode == "sim" else "iPhoneOS"
    if (metadata.get("CFBundleIdentifier") != WIDGET
            or metadata.get("CFBundleSupportedPlatforms") != [platform_name]
            or metadata.get("NSExtension", {}).get("NSExtensionPointIdentifier") != "com.apple.widgetkit-extension"
            or metadata.get("CFBundleExecutable") != "DaybookWidget-iPhone"
            or not os.access(ext / "DaybookWidget-iPhone", os.X_OK)
            or any(metadata.get(key) != host[key] for key in
                   ("CFBundleVersion", "CFBundleShortVersionString", "MinimumOSVersion"))):
        raise ValueError("Expected a matching Rune timer extension")
    return ext


def arguments(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", nargs="?", default="sim", choices=TARGETS)
    parser.add_argument("--release", action="store_true")
    parser.add_argument("--install", action="store_true", help="Install on one booted simulator")
    parser.add_argument("--sign", help="Device development signing identity")
    parser.add_argument("--profile", type=Path, help="Device provisioning profile for " + BUNDLE)
    parser.add_argument("--entitlements", type=Path, help="Matching device entitlements plist")
    parser.add_argument("--widget", action="store_true", help="Embed the timer in a device build")
    parser.add_argument("--widget-profile", type=Path, help="Device profile for " + WIDGET)
    parser.add_argument("--widget-entitlements", type=Path, help="Explicit timer extension entitlements")
    args = parser.parse_args(argv)
    if args.install and args.mode != "sim":
        parser.error("--install requires sim")
    signing = [args.sign, args.profile, args.entitlements]
    if any(x is not None for x in signing) and (not all(signing) or args.mode != "device"):
        parser.error("Device signing needs device, --sign, --profile and --entitlements together")
    widget_files = [args.widget_profile, args.widget_entitlements]
    if args.widget and args.mode != "device":
        parser.error("The simulator already embeds the widget")
    if any(widget_files) and not (args.widget and args.sign):
        parser.error("Widget provisioning requires --widget and host signing credentials")
    if args.widget and args.sign and not all(widget_files):
        parser.error("Signed widgets need --widget-profile and --widget-entitlements")
    return args


def build_environment(mode):
    # Inherited macOS SDK settings can otherwise override the iOS linker.
    env = dict(os.environ)
    env.pop("MACOSX_DEPLOYMENT_TARGET", None)
    sdk = "iphonesimulator" if mode == "sim" else "iphoneos"
    env["SDKROOT"] = subprocess.check_output(["xcrun", "--sdk", sdk, "--show-sdk-path"], text=True).strip()
    env["IPHONEOS_DEPLOYMENT_TARGET"] = MINIMUM
    return env


def main():
    args = arguments()
    if platform.system() != "Darwin" or platform.machine() != "arm64":
        raise SystemExit("Use an Apple silicon Mac with Xcode")

    target = TARGETS[args.mode]
    script, root = paths(target)
    profile = "release" if args.release else "debug"
    command = ["cargo", "build", "--locked", "-p", BINARY, "--bin", BINARY, "--target", target]
    if args.release:
        command.append("--release")
    subprocess.run(command, check=True, env=build_environment(args.mode))
    out = root / "ios" / args.mode / profile
    app = out / "SakinaRune.app"
    out.mkdir(parents=True, exist_ok=True)
    plist = out / "SakinaRune-Info.plist"
    plist.write_bytes(plistlib.dumps(info()))
    command = [
        "bash", script, "--target", args.mode, "--name", "SakinaRune",
        "--binary", root / target / profile / BINARY, "--bin", BINARY,
        "--display-name", "Sakina Rune", "--bundle-id", BUNDLE,
        "--version", "0.70", "--deployment-target", MINIMUM,
        "--info-plist", plist, "--privacy-manifest", Path(__file__).with_name("PrivacyInfo.xcprivacy"),
        "--icon", "iOS/Assets.xcassets/AppIcon.appiconset/Sakina.png", "--out", out,
    ]
    if args.sign and not args.widget:
        command.extend(["--sign", args.sign, "--provisioning-profile", args.profile,
                        "--entitlements", args.entitlements])
    subprocess.run(command, check=True)
    verify(app)
    if args.mode == "sim" or args.widget:
        subprocess.run(["scripts/rune-widget.sh", args.mode, app, profile.title()], check=True)
        extension = verify_widget(app, args.mode)
        if args.widget and args.sign:
            sign_pair(app, extension, args)
    if args.mode == "sim":
        sign_bundle(app, "-", None, {GROUPS: [GROUP]})
    if args.install:
        subprocess.run(["xcrun", "simctl", "install", "booted", app], check=True)
        subprocess.run(["xcrun", "simctl", "launch", "booted", BUNDLE], check=True)


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, plistlib.InvalidFileException, subprocess.CalledProcessError) as exc:
        sys.exit(f"iOS preview failed: {exc}")
