# Moving from Sakina 0.65 to the Rust preview

The reference is [0.65-preview](https://github.com/uabbasi/sakina/tree/d8b8fe35). Keep the original apps available. The new host uses [Rune](https://github.com/anomalyco/rune/tree/af2e602af290ded351091bb03aab8a2fccae90db) with a pinned Rust toolchain. It uses new application IDs so you can compare both apps without migrating a production database in place.

## Build a preview

Install rustup. At the repository root, run `cargo run --locked -- --example` for fictional data or `cargo run --locked` for the local workspace. Linux requires the runtime libraries for the selected display backend. Desktop Google, sharing, models and coach integrations are compiled for macOS and Linux. Windows currently runs the portable app subset.

| Target | Build | Result |
| --- | --- | --- |
| Apple silicon Mac | `scripts/rune-mac.sh` | Ad hoc app under `target/mac/build.*/Sakina Rune.app`, verified signature and synthetic Today capture |
| iPhone and iPad simulator | `scripts/rune-ios.sh sim` | Ad hoc app under `target/ios/sim/debug` with a separate WidgetKit extension |
| iPhone and iPad device | `scripts/rune-ios.sh device` | Unsigned bundle under `target/ios/device/debug` unless an explicit signing identity, profile and entitlements are provided |
| Android | `scripts/rune-android.sh arm64-v8a` | Verifies and stages a debug APK at `target/rune-android/arm64-v8a/sakina-rune-debug.apk` |

The Mac build uses Xcode, CMake and checksum-pinned upstream archives. The first build may take several minutes. `SAKINA_INCLUDE_MODELS=0 SAKINA_INCLUDE_SIGNAL=0` skips the optional bundled helpers for a UI-only build. Weights are a separate user-initiated download. See [iOS and iPadOS prerequisites and signing](../platforms/ios/README.md) and [Android prerequisites and widget tests](../platforms/android/README.md). The mobile builds require the matching Rust targets.

The Mac preview defaults to ad hoc signing. macOS can ask again for access after each rebuild. For repeated local installs, set `EXPANDED_CODE_SIGN_IDENTITY` to the same Apple Development identity when running `scripts/rune-mac.sh`. The app, widget and bundled helpers use that identity. Switching identities can require new permissions once. See [Apple’s guide to code signing requirements](https://developer.apple.com/documentation/technotes/tn3127-inside-code-signing-requirements).

## Try a copy

1. Export a Daybook JSON backup from 0.65 and keep it outside the preview. Retain copies of the original vault, task Markdown and finance exports. Keep sensitive exports local. Sakina writes readable documents. On iPhone it requires protected data to be available and requests complete protection for new workspace saves. Existing files gain protection on their next save. Exports use the destination’s safeguards.
2. Open the new app. Exit the fictional day. In **Daybook**, select the JSON backup and review additions, changes, removals and repaired links before saving. For Daylio, choose the CSV and optional companion ZIP together. Review changes again after relaunch.
3. For a fuller Android migration, use **Save Rune transfer** in the updated reference Daybook app built from this branch. The published 0.65 APK predates this button. On a fresh Rune workspace choose **Settings → Move from Sakina 0.65 → Choose Android transfer**. The app stages copies of notes and tasks, checks their content and saves a relative pointer and journal, finance, reading and planning state together. Android package identity, login credentials, backup destinations and permissions stay separate. Never uninstall Daybook to change signing keys.
4. On Apple platforms you can also choose copies of the original journal and finance files from **Settings → Move from Sakina 0.65**. Each destination section must be empty. For normal updates use the journal and finance import controls and read the preview first. **Review saved Apple files** works only when the host has access to a reference installation’s files in its own container. It checks the journal, statement, portfolio and local iPhone Markdown before and after review. The separate preview cannot read the other app’s sandbox.
5. To work with Markdown, choose a **copy** of the folder in Settings. A connected vault is writable. A task edit can change `Sakina Tasks.md` in that folder. An ordinary task transfer carries the task rows only. Selecting a different folder resets planning choices and disconnects sharing. Compare the original files to your saved copies before switching tools.
6. Confirm counts, active timer start and target, goal history, entry dates, task completion, balances by date, currency, holdings and lots. Reconnect services explicitly. A local example, a simulator launch or a successful deserialization cannot verify a live account.

For rollback, quit the preview and reopen 0.65 with the original data. Export any new preview records separately and review them before importing. No automatic reverse sync exists. Never point two writers at the same live vault during evaluation.

## Permissions and saved destinations

- Each paired phone can read and edit tasks. Review additional summary lines for each device or grant note questions separately. Refresh the phone after changing permissions. The Mac withholds changed summary text until it has been reviewed again. Previously received text may remain visible on a phone. Desktop Coach saves reviewed reflections in topic-specific Markdown notes. Grant a phone the reviewed recent lines separately. Changing the source invalidates the grant.
- [Connect your ChatGPT plan](onboarding.md#connect-chatgpt) in the Rune desktop app. Sign in separately from the original Mac app. On Mac, Rune saves its own connection in Keychain. On Linux and Windows, sign in again after quitting.
- For a paired phone, allow cloud requests in **Chat** on Mac or Linux, then grant that phone note access and **Allow reviewed ChatGPT requests** separately. The phone displays the account, exact prompt and selected excerpt. Each edit requires a new review. Sending consumes one review ID, which expires after five minutes. Revoking the grant stops pending work. An already transmitted prompt cannot be recalled.
- On Android select **Phone notes folder** for a read-only Markdown tree. Sakina checks the saved read permission and makes those notes available to local passage search and on-device questions. New notes and tasks remain in app storage. These additional notes stay outside the phone-sharing, subscription and backup paths. For [Android Drive backup](../platforms/android/README.md#google-drive-backups), review the Google account and journal before sending. The daily schedule persists through Android WorkManager. Each successful send adds a new copy. Stop the schedule in Settings. Restore opens the same change review as a local Daybook import.
- Enable each automatic backup destination separately in Settings. A daily folder accepts up to 4 MiB per copy. The private receiver accepts up to 10 MiB. The app checks for changes while it runs. Reloading the workspace, changing vaults or quitting ends session-only access. Check the backup status after network errors or conflicts. The private receiver requires a fresh review each session.
- On iPhone and iPad choose a destination folder for a manual export. Sakina adds a unique suffix to the file name and publishes a complete new copy. If the provider rejects protected writes or an exclusive rename, choose a local folder in Files.
- On Apple platforms select **Remember and back up on launch** to reopen a daily backup folder on subsequent launches. This is independent of your notes folder. Sakina checks the directory identity, installation and last verified copy before replacing a file. A changed copy or an interrupted receipt update requires review. **Stop and forget folder** removes the grant and leaves existing copies intact. A write already in progress may finish. The app must be running to back up.
- On Apple platforms the preview keeps a security-scoped bookmark for a selected notes folder in the local workspace. After a failed identity check, grant access again in Settings. Copied external files, account tokens and bookmark grants have different lifetimes. Keep workspace files private.

## Implementation map

| Area | Rust and Rune behavior | Remaining release work |
| --- | --- | --- |
| Shared domain | Planner policies, Markdown capture and search, journal and Daylio, finance, sources, assistant and pairing are separate crates. | Compare real account and device results with the [reference platform matrix](platforms.md). |
| Storage and extensions | Conditional writes, independent vault access, optional SQLite and local modules with explicit count grants. See the [ontology](ontology.md) and [module author guide](modules.md). | Confirm platform file-provider persistence, protected-data behavior and recovery with large real exports. |
| [Welcome and connections](onboarding.md) | Optional setup, assistant name, Apple calendars, reminders and contacts, Google Desktop OAuth, optional Mac Keychain renewal, phone calendars, reviewed imports and contact notes. | Supply a Sakina-owned Desktop client to enable the Google shortcut. Verify permissions, real accounts and device revocation. |
| Today and notes | Planning, dismiss and restore, brief timing, meeting excerpts, source selection, task edits and passage review. | Verify calendar permission changes on real devices, recurring imports and background refresh behavior. |
| Finance and sources | Reviewed files, ledger and category drill-down, holdings, lots, Atlas playback, quotes, news, classes, boards and desktop Google/Tiller. | Session-only connections need reconnection. Verify each live service, scope, refresh and revocation. |
| [Chat](conversation.md) and coaching | Source search, optional graph lookup, model comparison, local creative workflows, Apple and Gemini Nano adapters, desktop Qwen and Gemma helper, [ChatGPT sign-in and model selection](model-routing.md#chatgpt-accounts-and-models), activity history, saved coach reflections, Hermes exchange and messaging controls. | Verify live ChatGPT consent, renewal and revocation, Android on-device inference, long-lived coach history, scheduled work and Hermes runtime behavior. |
| Phone sharing | Explicit pairing, task reads and edits, per-device summaries, note access and reviewed questions from paired phones and browsers. | Validate live Tailscale routing, source questions, coach reflections and paired cloud review. |
| Daybook | Local journal, timer, reminders, imports, trends and goals. Android includes native timer and mood widgets. Mac includes the menu timer and WidgetKit bundle. | Verify physical alarms, reboot, notifications, provisioned widget groups and existing backup schedules. Use the optional `device --widget` build for the iPhone extension. Ad hoc Mac signing cannot establish the shared widget group. |
| Installation | Isolated Mac, iPhone and Android builds plus the desktop Cargo entry point. | Confirm production-signed in-place upgrades, original identities and rollback before retiring legacy entry points. |

## Release checks

Run `scripts/rune-check.sh` on Linux and macOS. It checks formatting, strict Clippy, Rust tests, packaging tests, the example graph, published vocabulary and module schema drift, and a headless Rune render. Use `cargo test --locked -p sakina-app --features sqlite` on Windows. Account-dependent checks require separate evidence.

On an Apple silicon Mac, build the simulator app, boot a disposable iPhone or iPad simulator and run `scripts/rune-ios-test.sh SIMULATOR_UDID` with XcodeGen installed. The test runner launches the preview by bundle ID with synthetic records. On an Android 16 emulator, follow the isolated instrumentation commands in the [Android guide](../platforms/android/README.md). Also run the original Swift, Xcode, Daybook Gradle and backup receiver tests to keep the reference behavior measurable.

### Upgrade rehearsals

These scripts exercise installation and rollback with fictional records. They do not change a production signer or access an existing personal installation.

- On an Apple silicon Mac run `scripts/rune-ios.sh sim`, then `scripts/rune-ios-upgrade.sh SIMULATOR_UDID` on a disposable, booted iPhone simulator. The script builds the reference app, or accepts a second argument pointing to a reference simulator bundle. It re-signs two simulator copies with a unique identifier and omits their extensions. It seeds five files, tests the import through the interface, relaunches, installs the reference copy again and checks the originals and imported records. The test app remains in the disposable simulator.
- Run `scripts/rune-android-upgrade.sh arm64-v8a` with an Android 16 system image and the [Android prerequisites](../platforms/android/README.md). The rehearsal uses a new emulator, the same debug package and signer, a seeded Room database and DataStore settings. It exercises decline, retry, import and rollback. The test configuration excludes the legacy workers and widgets.
- To test desktop local answers separately, run `scripts/rune-model-test.sh gemma` and `scripts/rune-model-test.sh qwen` on an Apple silicon Mac. Each uses an isolated sandbox host and downloads and verifies public weights. Allow approximately 1.93 GB of network traffic for both models in addition to the helper build.

### Distribution

Before switching the distributed apps, require all of the following.

- Run both versions against the same synthetic records, then compare a user-approved copy of representative data. Include a corrupted transfer, stale preview, interrupted write and repeated import. Check that each rejected operation leaves the last readable copy intact.
- Test a signed upgrade on a physical iPhone and Android device with the correct team, groups, Android signer and package ID. Check launch while locked, permission revocation, restart, widgets, notifications and local storage access.
- Exercise the complete account-backed flows, including disconnect, rate limits and stale sessions. Confirm that disconnected sources cannot appear in replies or exports.
- Verify production signing, privacy disclosures, entitlements and distribution packages. Restore the original release and recover its data from the saved copies. Only then switch the release tooling and retire the reference apps.
