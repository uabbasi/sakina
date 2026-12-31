# Sakina Rune on iPhone and iPad

[Walk through the phone screens](../../docs/walkthrough.md). In the app, choose **Take a tour** on the welcome screen or in Today. You can also open **More → Settings**.

On an Apple silicon Mac with Xcode and the workspace Rust toolchain, run from the repository root.

```sh
rustup target add aarch64-apple-ios-sim aarch64-apple-ios
scripts/rune-ios.sh sim
scripts/rune-ios.sh device
```

With one iOS 17 or newer simulator booted, use `scripts/rune-ios.sh sim --install` to install and launch. Check the visible app, keyboard, rotation and return from background separately. Use `--release` for optimized builds. The script stages the preview under Cargo’s target directory at `ios/<sim|device>/<debug|release>/SakinaRune.app`.

The simulator uses ad hoc signing. The device command builds an unsigned bundle unless you supply all three arguments `--sign "Apple Development: ..."`, `--profile /path/to/file.mobileprovision` and `--entitlements /path/to/entitlements.plist` for the preview. Keep these files outside the repository. Device builds require provisioning and a separate on-device test before distribution.

The preview identifier `org.sakina.workspace.iphone.rune` gives this app its own container alongside Sakina 0.65. The standalone Rune binary owns the UIKit lifecycle. The simulator includes a separate timer widget, app group and sakina-rune URL scheme. The [privacy manifest](PrivacyInfo.xcprivacy) declares access to file metadata in the sandbox and folders the user selects, using [Apple’s required reasons](https://developer.apple.com/documentation/bundleresources/app-privacy-configuration/nsprivacyaccessedapitypes/nsprivacyaccessedapitype). Review all integrations and disclosures again before distribution.

## Personal Knowledge Graph

[Start with calendar invitations, Mail or Messages](../../docs/apple-activity.md). On a test phone, choose a folder in Files and verify that a reviewed person is linked from the day. Check limited Contacts access and revocation, lock and unlock, and confirm you can reopen the folder. Use fictional sender lists. The simulator alone cannot establish which Shortcuts actions or account data are available on a particular phone.

## Run the app and test the interface

With more than one simulator booted, choose one by UDID. Use the simulator bundle from the build above.

```sh
xcrun simctl list devices booted
app=target/ios/sim/debug/SakinaRune.app
xcrun simctl install "$UDID" "$app"
xcrun simctl launch "$UDID" org.sakina.workspace.iphone.rune --example
scripts/rune-ios-test.sh "$UDID"
```

The test script requires XcodeGen. It runs navigation, rotation, task typing, background and resume, note inspection, planning and Daybook undo against fictional records. Repeat on an iPad simulator. For a separate synthetic upgrade and rollback use [the rehearsal instructions](../../docs/rune-migration.md#upgrade-rehearsals). Simulator results do not establish physical device protection, notification delivery or provisioning.

On a device, try a **copy** of a notes folder, revoke access, and check the next launch. Test a manual export with Files. The app writes a new, uniquely named document to the selected folder. To test the daily journal backup, enable **Remember and back up on launch** and restart. Compare the exported journal, then choose **Stop and forget folder** and confirm that a relaunch leaves it unchanged.

Run `cargo test --locked -p sakina-tools --bin ios` to check the bundle verifier on any development host. These tests do not require Xcode.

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
