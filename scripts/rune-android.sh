#!/usr/bin/env bash
# Build an isolated debug APK. Never install or modify a device here.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"

abi=${1:-arm64-v8a}
case "$abi" in
    arm64-v8a) triple=aarch64-linux-android ;;
    x86_64) triple=x86_64-linux-android ;;
    *) echo "Usage: $0 [arm64-v8a|x86_64]" >&2; exit 2 ;;
esac
case "$(uname -s)" in
    Darwin) host=darwin-x86_64; sdk="$HOME/Library/Android/sdk" ;;
    Linux) host=linux-x86_64; sdk="$HOME/Android/Sdk" ;;
    *) echo "Use macOS or Linux." >&2; exit 2 ;;
esac
export ANDROID_HOME=${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$sdk}}
export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/27.2.12479018"
tools="$ANDROID_HOME/build-tools/36.0.0"
bin="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/$host/bin"
# NDK r27 provides up to API 35. The manifest sets the runtime requirement.
cc="$bin/${triple}35-clang"
for tool in "$cc" "$bin/llvm-ar" "$tools/apksigner" "$tools/zipalign" "$tools/aapt2"; do
    [[ -x "$tool" ]] || { echo "Missing Android tool: $tool" >&2; exit 1; }
done
env_key=${triple//-/_}
target_key=$(printf '%s' "$env_key" | tr '[:lower:]' '[:upper:]')
export "CC_$env_key=$cc" "AR_$env_key=$bin/llvm-ar" "CXX_$env_key=$cc++"
export "CARGO_TARGET_${target_key}_LINKER=$cc"
export "CARGO_TARGET_${target_key}_RUSTFLAGS=-Clink-arg=-Wl,-z,max-page-size=16384"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target}"
mkdir -p "$CARGO_TARGET_DIR"
CARGO_TARGET_DIR=$(cd "$CARGO_TARGET_DIR" && pwd)
export CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-2}
export CARGO_PROFILE_DEV_DEBUG=${CARGO_PROFILE_DEV_DEBUG:-0}

cargo build --locked -p sakina-app --lib --target "$triple"
lib="$CARGO_TARGET_DIR/$triple/debug/libsakina_app.so"
"$bin/llvm-nm" -D --defined-only "$lib" | grep ' JNI_OnLoad$' >/dev/null || {
    echo "Missing Rune JNI entry point in $lib" >&2
    exit 1
}
rune_host=$(cargo metadata --format-version 1 --locked --filter-platform "$triple" | python3 -c '
import json, pathlib, sys
[rune] = [p for p in json.load(sys.stdin)["packages"] if p["name"] == "rune"]
print(pathlib.Path(rune["manifest_path"]).parent / "android/src/main/java")
')
stage="$CARGO_TARGET_DIR/rune-android/$abi"
mkdir -p "$stage/jni/$abi" "$stage/res/mipmap-xxxhdpi"
cp "$lib" "$stage/jni/$abi/"
cp Native/Assets.xcassets/AppIcon.appiconset/icon-256@1x.png "$stage/res/mipmap-xxxhdpi/sakina.png"
Daybook/gradlew --max-workers=2 -p platforms/android -PruneHost="$rune_host" -Pstaging="$stage" assembleDebug
apk=platforms/android/build/outputs/apk/debug/sakina-rune-debug.apk
python3 platforms/android/verify.py "$apk" "$tools" "$abi"
cp "$apk" "$stage/"
echo "APK: $stage/$(basename "$apk")"
