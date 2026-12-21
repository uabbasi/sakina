# Sakina Rune on iPhone

On an Apple silicon Mac with Xcode and the workspace Rust toolchain, run from the repository root.

```sh
rustup target add aarch64-apple-ios-sim aarch64-apple-ios
scripts/rune-ios.sh sim
scripts/rune-ios.sh device
```

With one iOS 17 or newer simulator booted, use `scripts/rune-ios.sh sim --install` to install and launch. Check the visible app, keyboard, rotation and return from background separately. Use `--release` for optimized builds. The script stages the preview under Cargo’s target directory at `ios/<sim|device>/<debug|release>/SakinaRune.app`.

The simulator uses ad hoc signing. The device command builds an unsigned bundle unless you supply all three arguments `--sign "Apple Development: ..."`, `--profile /path/to/file.mobileprovision` and `--entitlements /path/to/entitlements.plist` for the preview. Keep these files outside the repository. Device builds require provisioning and a separate on-device test before distribution.

The preview identifier `org.sakina.workspace.iphone.rune` gives this app its own container alongside Sakina 0.65. The standalone Rune binary owns the UIKit lifecycle. The simulator includes a separate timer widget, app group and sakina-rune URL scheme. The device build requires separately provisioned widget support before distribution. The bundler supplies a default privacy manifest that requires review against the final native integrations before distribution.

Run `python3 platforms/ios/test_bundle.py` to check the bundle verifier on any development host. These tests do not require Xcode.
