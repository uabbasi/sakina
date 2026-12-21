# Sakina Rune development APK

Run `scripts/rune-android.sh arm64-v8a` from the repository root. For an Intel emulator use `scripts/rune-android.sh x86_64`. Install the corresponding Rust target with `rustup target add aarch64-linux-android` or `rustup target add x86_64-linux-android`.

The script uses JDK 21, Python 3, Android SDK platform 37, build tools 36.0.0, NDK 27.2.12479018, and the Daybook Gradle wrapper. Set `ANDROID_HOME` if the SDK is outside the standard directory. Cargo supplies the Rune Android host from the same revision as the Rust library. The script verifies the JNI entry point, alignment, signature, manifest and ELF architecture, then prints the APK location.

Use an Android 16 (API 36) or later emulator. This debug APK runs as `io.abbasi.sakina.rune.dev` with `dev.rune.RuneActivity`. It cannot access an existing Daybook database, and the script never installs or launches it. Use synthetic data to check launch, keyboard input, rotation, background and resume, TalkBack and persistence across relaunch.

An update to an existing journal still requires the original application ID, original signing key and a validated Room migration. This host intentionally has no production signing configuration.
