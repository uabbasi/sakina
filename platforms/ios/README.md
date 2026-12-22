# Sakina Rune on iPhone

On an Apple silicon Mac with Xcode and the workspace Rust toolchain, run from the repository root.

```sh
rustup target add aarch64-apple-ios-sim aarch64-apple-ios
scripts/rune-ios.sh sim
scripts/rune-ios.sh device
```

With one iOS 17 or newer simulator booted, use `scripts/rune-ios.sh sim --install` to install and launch. Check the visible app, keyboard, rotation and return from background separately. Use `--release` for optimized builds. The script stages the preview under Cargo’s target directory at `ios/<sim|device>/<debug|release>/SakinaRune.app`.

The simulator uses ad hoc signing. The device command builds an unsigned bundle unless you supply all three arguments `--sign "Apple Development: ..."`, `--profile /path/to/file.mobileprovision` and `--entitlements /path/to/entitlements.plist` for the preview. Keep these files outside the repository. Device builds require provisioning and a separate on-device test before distribution.

The preview identifier `org.sakina.workspace.iphone.rune` gives this app its own container alongside Sakina 0.65. The standalone Rune binary owns the UIKit lifecycle. The simulator includes a separate timer widget, app group and sakina-rune URL scheme. The bundler supplies a default privacy manifest that requires review against the final native integrations before distribution.

Run `python3 platforms/ios/test_bundle.py` to check the bundle verifier on any development host. These tests do not require Xcode.

## iPhone timer widget

Run `scripts/rune-ios.sh device --widget` to cross-build the app and the embedded WidgetKit extension without device signing. The default `device` build still omits the extension. The app shows the sharing switch only when it can use the embedded widget and its shared container. Sharing is off until enabled in Daybook.

For a development install with the widget, supply two separate profiles and two corresponding entitlement plists. Use the same Apple Development certificate and team, an App ID prefix matching that team, at least one common provisioned iPhone and the single preview app group in both profiles. Keep all signing files outside the checkout.

| Entitlement | App | Widget |
| --- | --- | --- |
| `application-identifier` | `TEAMID.org.sakina.workspace.iphone.rune` | `TEAMID.org.sakina.workspace.iphone.rune.timer` |
| `com.apple.developer.team-identifier` | `TEAMID` | `TEAMID` |
| `com.apple.security.application-groups` | Array containing only `group.org.sakina.rune.daybook` | Same array |

Replace `TEAMID` with the ten-character team identifier. The only additional permitted claim is the optional boolean `get-task-allow` set to true. For this mode, pass the signing certificate's 40-character hexadecimal fingerprint in `--sign`.

```sh
scripts/rune-ios.sh device --widget --sign "$CERTIFICATE_FINGERPRINT" \
  --profile "$HOST_PROFILE" --entitlements "$HOST_ENTITLEMENTS" \
  --widget-profile "$WIDGET_PROFILE" --widget-entitlements "$WIDGET_ENTITLEMENTS"
```

The script checks both profile payloads before signing, signs the extension first, then verifies signatures and signed entitlements. These are local consistency checks. [Apple's profile documentation](https://developer.apple.com/documentation/technotes/tn3125-inside-code-signing-provisioning-profiles) explains the limits of inspecting decoded profiles. Validate the final signed build on the provisioned iPhone. Add the widget, enable sharing, start and stop a timer, then disable sharing and confirm it clears.
