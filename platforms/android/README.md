# Sakina Rune development APK

Run `scripts/rune-android.sh arm64-v8a` from the repository root. For an Intel emulator use `scripts/rune-android.sh x86_64`. Install the corresponding Rust target with `rustup target add aarch64-linux-android` or `rustup target add x86_64-linux-android`.

The script uses JDK 21, Python 3, Android SDK platform 37, build tools 36.0.0, NDK 27.2.12479018, and the Daybook Gradle wrapper. Set `ANDROID_HOME` if the SDK is outside the standard directory. Cargo supplies the Rune Android host from the same revision as the Rust library. The script verifies the JNI entry point, alignment, signature, manifest and ELF architecture, then prints the APK location.

Use an Android 16 (API 36) or later emulator. This debug APK runs as `io.abbasi.sakina.rune.dev` with `dev.rune.RuneActivity`. It cannot access an existing Daybook database, and the script never installs or launches it. Use synthetic data to check launch, keyboard input, rotation, background and resume, TalkBack and persistence across relaunch.

An update to an existing journal still requires the original application ID, original signing key and a validated Room migration. This host intentionally has no production signing configuration.

## Daybook timers and widgets

In Settings, use **Allow notifications** to enable the timer and reminders. Last meal and begin reminders require a saved start time. Android delivers them in a ten-minute window. Goal reminders use the active fast’s target. The timer card and Daybook widget use a non-waking alarm to update progress while the screen is on. The private development APK uses the baseline exact alarm permission for that purpose. Review distribution requirements before creating a store build.

The launcher offers **Daybook** and **How’s your day?**. Start on the Daybook widget saves through the Rust journal, even when Rune is closed. A mood face opens a draft for review. The widget never receives journal notes or activities. On a fresh install enable mood tracking in Daybook first. The Android bridge reads only the default local Rune workspace. Boot, clock and time zone changes schedule fresh alarms.

## Google Drive backups

The ordinary APK uses the Android Google Play authorization sheet and the same `drive.file` scope as Daybook. The Google Cloud project needs an Android OAuth client matching the package ID and signer SHA-1. The original Daybook client alone cannot authorize a new development package. No OAuth secret belongs in the APK.

In Settings, choose **Connect Google Drive** and check the account. Connection alone uploads nothing. **Review Drive backup** shows the journal counts before a one-time send or optional daily schedule. Each upload creates another readable JSON file in a private Daybook folder at the root of My Drive. Copies accumulate until you remove them in Drive. Sakina reads back the bytes before recording success. Empty journals and copies larger than 4 MiB are refused.

Daily uses Android WorkManager with a network requirement. **Stop daily Drive backups** cancels the schedule. **Disconnect on this device** also removes the account binding. Neither action deletes existing copies or withdraws the Google account’s grant. You can remove that grant in Google account settings. A transfer already sent may finish.

**Find Drive copies** lists accessible, privately owned journal files, including the original `daybook-backup.json`. Choose a copy to review its changes, then confirm or cancel the merge. An older file created by another OAuth project may be invisible. In that case download it from Drive and use Daybook’s JSON import.

## Phone notes folder

Choose a folder in Settings to grant read access through Android’s document picker. The app remembers the grant, reads Markdown into memory and keeps new notes and tasks in its private folder. **Refresh folder** re-reads documents and **Disconnect folder** stops reading and releases the grant acquired here. The browser skips hidden and private folders, tasks, and files over 256 KB. Scans stop at 500 files or folders or a 16 MiB reading budget. The count indicates skipped files or a limited scan. On-device Ask can use the selected folder. Its existing activity history is separate from this grant.

## Phone calendar

In Settings, choose **Read today’s calendar** and authorize Android’s calendar permission. Today uses the visible calendars set to sync on the phone. The reader skips declined and canceled meetings. Free events leave time available. All-day events occupy the phone’s local day, including during daylight saving changes. A visible calendar with no events still confirms availability. A failed read or no visible calendar leaves phone availability unknown.

Native events refresh every minute while connected. **Disconnect phone calendar** clears them from planning. Revoking Android permission or closing the session also clears them. Event titles stay in memory. Dismissing meeting prep keeps the event ID. An imported file and its separate daily confirmation survive disconnection.

## On-device answers

In Ask, search for a passage and choose **Ask Gemini Nano on this phone**. The phone checks the system model’s status for that request. If the model is unavailable, Sakina leaves the passage available and does not request a download or send the question to another service. Stop cancels the request. The bridge closes its model client and drops the reply. Sakina keeps the activity record locally.

## Isolated timer, calendar and Nano tests

Use a disposable Android 16 emulator. The following commands require its explicit serial number in `ANDROID_SERIAL`. They install only the test sandbox and its instrumentation runner. The build script by itself does not install anything.

```bash
scripts/rune-android.sh arm64-v8a --timer-tests
dir="${CARGO_TARGET_DIR:-target}/rune-android/arm64-v8a/sandbox"
app=io.abbasi.sakina.rune.dev.sandbox
device() { adb -s "${ANDROID_SERIAL:?Set the test emulator serial}" "$@"; }
device install -r "$dir/sakina-rune-debug.apk"
device install -r "$dir/sakina-rune-debug-androidTest.apk"
device shell pm grant "$app" android.permission.POST_NOTIFICATIONS
user_id=$(device shell am get-current-user)
device shell appwidget grantbind --package "$app" --user "$user_id"
device shell am instrument -w "$app.test/androidx.test.runner.AndroidJUnitRunner"
device shell appwidget revokebind --package "$app" --user "$user_id"
```

The build runs the host policy tests. Instrumentation exercises JNI against synthetic state, binds both widgets to a test launcher, inflates the supported layouts, checks goal delivery and tests timer-card dismissal. It also checks calendar permission loss, missing providers and DST behavior. Five Nano checks cover the JNI signatures, unavailable models, empty replies, provider errors and cancellation during status checks or generation. Four synthetic document-tree tests cover excluded paths, revoked access, malformed documents and scan limits. Five synthetic Drive tests check private scope, pagination, account binding, upload verification and restore versions. Expect twenty-two passing instrumentation tests.

The sandbox omits the Google sign-in client, Drive transport and daily Drive worker. The sandbox APK links a synthetic calendar provider in place of Android’s content resolver. It omits ML Kit and answers explicit Nano requests with “Fictional answer from the sandbox.” To test the permission flow, launch the sandbox and select **Read today’s calendar**. Grant permission and verify that Today shows “Fictional workshop”. Revoke permission in Android settings and verify that the workshop disappears.

## Rehearse a same-ID upgrade and rollback

With JDK 21, Android SDK command-line tools, emulator, and the API 36 Google APIs image matching the host architecture installed, run the following from the repository root on Apple silicon. Use `x86_64` on an Intel host.

```sh
JAVA_HOME=$(/usr/libexec/java_home -v21) scripts/rune-android-upgrade.sh arm64-v8a
```

The script builds two debug APKs and verifies that they use the same signing certificate and `io.abbasi.daybook.dev`. The Gradle property `sakinaRehearsal` disables release variants and ignores household and release signing configuration. The ordinary build keeps the legacy launcher.

The test creates a temporary Pixel 6 AVD in read-only mode on port 5582. It refuses to use an occupied port and checks the new emulator’s name and transport ID before installing anything. The version 13 app writes synthetic Room and DataStore records. Version 14 replaces it in place. The native launcher asks before preparing a copy and accepts only Room v4. Rune asks separately before importing. The test cancels, retries, checks the journal, finance rows and Markdown files, then reinstalls version 13 using the debug downgrade flag and verifies both stores. The emulator exits on completion.

Rollback reopens the original Daybook data. Later Rune edits remain in its separate workspace. Rehearsal builds exclude the legacy background jobs and home screen components. This checks the data and launcher transition only. A production downgrade needs a separately signed recovery build with a suitable version code.
