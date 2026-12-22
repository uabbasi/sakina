#!/usr/bin/env bash
# Exercise the original Room app, in-place Rune update and rollback on a new AVD.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
abi=${1:-arm64-v8a}
case "$abi" in
    arm64-v8a) triple=aarch64-linux-android ;;
    x86_64) triple=x86_64-linux-android ;;
    *) echo "Usage: $0 [arm64-v8a|x86_64]" >&2; exit 2 ;;
esac
[[ $# -le 1 ]] || exit 2
case "$(uname -s)" in
    Darwin) sdk="$HOME/Library/Android/sdk" ;;
    Linux) sdk="$HOME/Android/Sdk" ;;
    *) exit 2 ;;
esac
export ANDROID_HOME=${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$sdk}}
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$root/target}
scripts/rune-android.sh "$abi"
stage=$(cd "$CARGO_TARGET_DIR/rune-android/$abi" && pwd)
out="$stage/rehearsal"
host=$(cargo metadata --format-version 1 --locked --filter-platform "$triple" | python3 -c '
import json, pathlib, sys
[rune] = [p for p in json.load(sys.stdin)["packages"] if p["name"] == "rune"]
print(pathlib.Path(rune["manifest_path"]).parent / "android/src/main/java")
')
mkdir -p "$out/kotlin"
# Both applications use their own generated resource namespace. Only the
# rehearsal combines the hosts, so import the legacy R class in this copy.
for src in platforms/android/src/main/kotlin/io/abbasi/sakina/rune/*.kt; do
    awk '{print} /^package / {print "import org.myfastingapp.app.R"}' "$src" >"$out/kotlin/${src##*/}"
done
gradle=(Daybook/gradlew --max-workers=2 -p Daybook)
build=Daybook/androidApp/build/rehearsal
# Save each build before the next Gradle configuration cleans stale outputs.
"${gradle[@]}" -PsakinaRehearsal=legacy :androidApp:assembleDebug :androidApp:assembleDebugAndroidTest
cp "$build/legacy/outputs/apk/debug/androidApp-debug.apk" "$out/legacy.apk"
cp "$build/legacy/outputs/apk/androidTest/debug/androidApp-debug-androidTest.apk" "$out/tests.apk"
"${gradle[@]}" -PsakinaRehearsal=rune -PruneHost="$host" -Pstaging="$stage" :androidApp:assembleDebug
cp "$build/rune/outputs/apk/debug/androidApp-debug.apk" "$out/rune.apk"
python3 platforms/android/rehearsal.py "$out" "$abi"
