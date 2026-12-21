# Sakina Rune development APK

Run `scripts/rune-android.sh arm64-v8a` from the repository root. For an Intel emulator use `scripts/rune-android.sh x86_64`. Install the corresponding Rust target with `rustup target add aarch64-linux-android` or `rustup target add x86_64-linux-android`.

The script uses JDK 21, Python 3, Android SDK platform 37, build tools 36.0.0, NDK 27.2.12479018, and the Daybook Gradle wrapper. Set `ANDROID_HOME` if the SDK is outside the standard directory. Cargo supplies the Rune Android host from the same revision as the Rust library. The script verifies the JNI entry point, alignment, signature, manifest and ELF architecture, then prints the APK location.

Use an Android 16 (API 36) or later emulator. This debug APK runs as `io.abbasi.sakina.rune.dev` with `dev.rune.RuneActivity`. It cannot access an existing Daybook database, and the script never installs or launches it. Use synthetic data to check launch, keyboard input, rotation, background and resume, TalkBack and persistence across relaunch.

An update to an existing journal still requires the original application ID, original signing key and a validated Room migration. This host intentionally has no production signing configuration.

## Daybook timers and widgets

In Settings, use **Allow notifications** to enable the timer and reminders. Last meal and begin reminders require a saved start time. Android delivers them in a ten-minute window. Goal reminders use the active fast’s target. The timer card and Daybook widget use a non-waking alarm to update progress while the screen is on. The private development APK uses the baseline exact alarm permission for that purpose. Review distribution requirements before creating a store build.

The launcher offers **Daybook** and **How’s your day?**. Start on the Daybook widget saves through the Rust journal, even when Rune is closed. A mood face opens a draft for review. The widget never receives journal notes or activities. On a fresh install enable mood tracking in Daybook first. The Android bridge reads only the default local Rune workspace. Boot, clock and time zone changes schedule fresh alarms.

## Phone calendar

In Settings, choose **Read today’s calendar** and authorize Android’s calendar permission. Today uses the visible calendars set to sync on the phone. The reader skips declined and canceled meetings. Free events leave time available. All-day events occupy the phone’s local day, including during daylight saving changes. A visible calendar with no events still confirms availability. A failed read or no visible calendar leaves phone availability unknown.

Native events refresh every minute while connected. **Disconnect phone calendar** clears them from planning. Revoking Android permission or closing the session also clears them. Event titles stay in memory. Dismissing meeting prep keeps the event ID. An imported file and its separate daily confirmation survive disconnection.

## Isolated timer and calendar tests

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

The build runs the host policy tests. Instrumentation exercises JNI against synthetic state, binds both widgets to a test launcher, inflates the supported layouts, checks goal delivery and tests timer-card dismissal. It also checks calendar permission loss, missing providers and DST behavior. Expect eight passing instrumentation tests.

The sandbox APK links a synthetic calendar provider in place of Android’s content resolver. To test the permission flow, launch the sandbox and select **Read today’s calendar**. Grant permission and verify that Today shows “Fictional workshop”. Revoke permission in Android settings and verify that the workshop disappears.
