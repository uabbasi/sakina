# Moving from Sakina 0.65 to the Rust preview

The reference is [0.65-preview](https://github.com/uabbasi/sakina/tree/d8b8fe35). Keep the original apps available. The new host uses [Rune](https://github.com/anomalyco/rune/tree/af2e602af290ded351091bb03aab8a2fccae90db) with a pinned Rust toolchain. It uses new application IDs so you can compare both apps without migrating a production database in place.

## Build a preview

Install rustup. At the repository root, run `cargo run --locked -- --example` for fictional data or `cargo run --locked` for the local workspace. Linux requires the runtime libraries for the selected display backend. Desktop Google, sharing, models and coach integrations are compiled for macOS and Linux. Windows currently runs the portable app subset.

| Target | Build | Result |
| --- | --- | --- |
| Apple silicon Mac | `scripts/rune-mac.sh` | Ad hoc app under `target/mac/build.*/Sakina Rune.app`, verified signature and synthetic Today capture |
| iPhone simulator | `scripts/rune-ios.sh sim` | Ad hoc app under `target/ios/sim/debug` with a separate WidgetKit extension |
| iPhone device | `scripts/rune-ios.sh device` | Unsigned bundle under `target/ios/device/debug` unless an explicit signing identity, profile and entitlements are provided |
| Android | `scripts/rune-android.sh arm64-v8a` | Verifies and stages a debug APK at `target/rune-android/arm64-v8a/sakina-rune-debug.apk` |

The Mac build uses Xcode, CMake and checksum-pinned upstream archives. The first build may take several minutes. `SAKINA_INCLUDE_MODELS=0 SAKINA_INCLUDE_SIGNAL=0` skips the optional bundled helpers for a UI-only build. Weights are a separate user-initiated download. See [iOS prerequisites and signing](../platforms/ios/README.md) and [Android prerequisites and widget tests](../platforms/android/README.md). The mobile builds require the matching Rust targets.

## Try a copy

1. Export a Daybook JSON backup from 0.65 and keep it outside the preview. Retain copies of the original vault, task Markdown and finance exports. Keep sensitive exports local. The preview does not encrypt local documents.
2. Open the new app. Exit the fictional day. In **Daybook**, select the JSON backup and review additions, changes, removals and repaired links before saving. For Daylio, choose the CSV and optional companion ZIP together. Review changes again after relaunch.
3. For a fuller Android migration, use **Save Rune transfer** in the updated reference Daybook app built from this branch. The published 0.65 APK predates this button. On a fresh Rune workspace choose **Settings → Move from Sakina 0.65 → Choose Android transfer**. The app stages copies of notes and tasks, checks their content and saves a relative pointer and journal, finance, reading and planning state together. Android package identity, login credentials, backup destinations and permissions stay separate. Never uninstall Daybook to change signing keys.
4. On Apple platforms you can also choose copies of the original journal and finance files from **Settings → Move from Sakina 0.65**. Each destination section must be empty. For normal updates use the journal and finance import controls and read the preview first.
5. To work with Markdown, choose a **copy** of the folder in Settings. A connected vault is writable. A task edit can change `Sakina Tasks.md` in that folder. An ordinary task transfer carries the task rows only. Selecting a different folder resets planning choices and disconnects sharing. Compare the original files to your saved copies before switching tools.
6. Confirm counts, active timer start and target, goal history, entry dates, task completion, balances by date, currency, holdings and lots. Reconnect services explicitly. A local example, a simulator launch or a successful deserialization cannot verify a live account.

For rollback, quit the preview and reopen 0.65 with the original data. Export any new preview records separately and review them before importing. No automatic reverse sync exists. Never point two writers at the same live vault during evaluation.

## Implementation map

| Area | Rust and Rune behavior | Remaining release work |
| --- | --- | --- |
| Shared domain | Planner policies, Markdown capture and search, journal and Daylio, finance, sources, assistant and pairing are separate crates. | Compare real account and device results with the [reference platform matrix](platforms.md). |
| Storage and extensions | Conditional writes, independent vault access, optional SQLite and local modules with explicit count grants. See the [ontology](ontology.md) and [module author guide](modules.md). | Confirm platform file-provider persistence, protected-data behavior and recovery with large real exports. |
| Today and notes | Planning, dismiss and restore, brief timing, meeting excerpts, source selection, task edits and passage review. | Verify calendar permission changes on real devices, recurring imports and background refresh behavior. |
| Finance and sources | Reviewed files, ledger and category drill-down, holdings, lots, Atlas playback, quotes, news, classes, boards and desktop Google/Tiller. | Session-only connections need reconnection. Verify each live service, scope, refresh and revocation. |
| Ask and coaching | Source search, Apple adapter, desktop Qwen and Gemma helper, reviewed subscription requests, activity history, Hermes exchange and messaging controls. | The subscription adapter currently expects host session configuration. Verify login continuity, Android on-device inference, long-lived coach history, scheduled work and Hermes runtime behavior. |
| Phone sharing | Explicit pairing, task reads and edits, separate grant per device for note questions, native phone and browser access. | Validate live Tailscale routing, all optional shared summaries and paired cloud review. |
| Daybook | Local journal, timer, reminders, imports, trends and goals. Android includes native timer and mood widgets. Mac includes the menu timer and WidgetKit bundle. | Verify physical alarms, reboot, notifications, provisioned widget groups and existing backup schedules. The development iPhone device package omits the widget. |
| Installation | Isolated Mac, iPhone and Android builds plus the desktop Cargo entry point. | Confirm signed in-place upgrades, original identities and rollback before retiring legacy entry points. |

## Release checks

Run `scripts/rune-check.sh` on Linux and macOS. It checks formatting, strict Clippy, Rust tests, packaging tests, the example graph, published vocabulary and module schema drift, and a headless Rune render. Use `cargo test --locked -p sakina-app --features sqlite` on Windows. Account-dependent checks require separate evidence.

On an Apple silicon Mac, build the simulator app, boot a disposable iPhone simulator and run `scripts/rune-ios-test.sh SIMULATOR_UDID` with XcodeGen installed. The test runner launches the preview by bundle ID with synthetic records. On an Android 16 emulator, follow the isolated instrumentation commands in the [Android guide](../platforms/android/README.md). Also run the original Swift, Xcode, Daybook Gradle and backup receiver tests to keep the reference behavior measurable.

Before switching the distributed apps, require all of the following.

- Run both versions against the same synthetic records, then compare a user-approved copy of representative data. Include a corrupted transfer, stale preview, interrupted write and repeated import. Check that each rejected operation leaves the last readable copy intact.
- Test a signed upgrade on a physical iPhone and Android device with the correct team, groups, Android signer and package ID. Check launch while locked, permission revocation, restart, widgets, notifications and local storage access.
- Exercise the complete account-backed flows, including disconnect, rate limits and stale sessions. Confirm that disconnected sources cannot appear in replies or exports.
- Verify production signing, privacy disclosures, entitlements and distribution packages. Restore the original release and recover its data from the saved copies. Only then switch the release tooling and retire the reference apps.
