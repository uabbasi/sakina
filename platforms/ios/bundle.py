"""Build a separate Sakina preview using the iOS bundler from Cargo's Rune pin."""

import argparse
import json
import os
from pathlib import Path
import platform
import plistlib
import subprocess
import sys

BUNDLE = "org.sakina.workspace.iphone.rune"
MINIMUM = "17.0"
BINARY = "sakina-app"
TARGETS = {"sim": "aarch64-apple-ios-sim", "device": "aarch64-apple-ios"}


USAGE = {
    "NSCalendarsFullAccessUsageDescription": "Read today’s events to prepare your brief and find time for your plan.",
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


def paths(target):
    metadata = json.loads(subprocess.check_output([
        "cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", target,
    ]))
    rune, = (p for p in metadata["packages"] if p["name"] == "rune")
    script = Path(rune["manifest_path"]).parents[2] / "scripts" / "ios-app"
    if not script.is_file():
        raise ValueError("Missing scripts/ios-app in the pinned Rune source")
    return script, Path(metadata["target_directory"])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", nargs="?", default="sim", choices=TARGETS)
    parser.add_argument("--release", action="store_true")
    parser.add_argument("--install", action="store_true", help="Install on one booted simulator")
    parser.add_argument("--sign", help="Device development signing identity")
    parser.add_argument("--profile", type=Path, help="Device provisioning profile for " + BUNDLE)
    parser.add_argument("--entitlements", type=Path, help="Matching device entitlements plist")
    args = parser.parse_args()
    if args.install and args.mode != "sim":
        parser.error("--install requires sim")
    signing = [args.sign, args.profile, args.entitlements]
    if any(signing) and (not all(signing) or args.mode != "device"):
        parser.error("Device signing needs device, --sign, --profile and --entitlements together")
    if platform.system() != "Darwin" or platform.machine() != "arm64":
        parser.error("Use an Apple silicon Mac with Xcode")

    target = TARGETS[args.mode]
    script, root = paths(target)
    profile = "release" if args.release else "debug"
    command = ["cargo", "build", "--locked", "-p", BINARY, "--bin", BINARY, "--target", target]
    if args.release:
        command.append("--release")
    subprocess.run(command, check=True, env={**os.environ, "IPHONEOS_DEPLOYMENT_TARGET": MINIMUM})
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
        "--info-plist", plist,
        "--icon", "iOS/Assets.xcassets/AppIcon.appiconset/Sakina.png", "--out", out,
    ]
    if args.sign:
        command.extend(["--sign", args.sign, "--provisioning-profile", args.profile,
                        "--entitlements", args.entitlements])
    subprocess.run(command, check=True)
    if args.mode == "sim":
        subprocess.run(["scripts/rune-widget.sh", "sim", app], check=True)
        subprocess.run(["codesign", "--force", "--sign", "-", "--entitlements", "platforms/ios/RuneTimer.entitlements", app], check=True)
        subprocess.run(["codesign", "--verify", "--strict", app], check=True)
    verify(app)
    if args.install:
        subprocess.run(["xcrun", "simctl", "install", "booted", app], check=True)
        subprocess.run(["xcrun", "simctl", "launch", "booted", BUNDLE], check=True)


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.CalledProcessError) as exc:
        sys.exit(f"iOS preview failed: {exc}")
