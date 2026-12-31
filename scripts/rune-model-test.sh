#!/bin/bash
# Compile a separate App Sandbox host. macOS only permits the signed child
# helper to inherit a sandbox when its parent runs inside one.
set -euo pipefail
cd "$(dirname "$0")/.."
case "${1:-}" in
    qwen|gemma) ;;
    *) echo "Choose qwen (1.12 GB) or gemma (806 MB)." >&2; exit 2 ;;
esac
cargo build --locked -p sakina-assistant --example check_model --features https
root="${CARGO_TARGET_DIR:-target}"
stage=$(mktemp -d "$root/model-test.XXXXXXXX")
app="$stage/ModelTest.app"
mkdir -p "$app/Contents/MacOS"
cp "$root/debug/examples/check_model" "$app/Contents/MacOS/check_model"
cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>org.sakina.rune.modeltest</string>
<key>CFBundleExecutable</key><string>check_model</string>
<key>CFBundlePackageType</key><string>APPL</string>
</dict></plist>
PLIST
SRCROOT="$PWD" TARGET_BUILD_DIR="$stage" CONTENTS_FOLDER_PATH="ModelTest.app/Contents" UNLOCALIZED_RESOURCES_FOLDER_PATH="ModelTest.app/Contents/Resources" ARCHS=arm64 bash scripts/embed-local-model.sh
codesign --sign - --entitlements platforms/mac/Sakina.entitlements "$app"
codesign --verify --deep --strict "$app"
"$app/Contents/MacOS/check_model" "$1" --temporary
