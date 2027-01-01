#!/bin/bash
# Build a preview with a distinct bundle ID. No installed app is touched.
set -euo pipefail
cd "$(dirname "$0")/.."
[[ $(uname -s) == Darwin && $(uname -m) == arm64 ]] || { echo "Requires an Apple silicon Mac with Xcode" >&2; exit 1; }
export MACOSX_DEPLOYMENT_TARGET=14.0
if [[ ${SAKINA_REQUIRE_GOOGLE_CLIENT:-0} = 1 && -z ${SAKINA_GOOGLE_CLIENT_FILE:-} ]]; then
    echo "Set SAKINA_GOOGLE_CLIENT_FILE to the Sakina Desktop OAuth client for this release." >&2
    exit 1
fi
cargo build --locked -p sakina-app --bin sakina-app
out="${CARGO_TARGET_DIR:-target}/mac"
mkdir -p "$out"
stage=$(mktemp -d "$out/build.XXXXXXXX")
app="$stage/Sakina Rune.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$stage/Sakina.iconset"
cp "${CARGO_TARGET_DIR:-target}/debug/sakina-app" "$app/Contents/MacOS/Sakina"
scripts/rune-web.sh
mkdir -p "$app/Contents/Resources/RuneWeb"
cp "${CARGO_TARGET_DIR:-target}/rune-web/"{client.js,sakina_bg.wasm} "$app/Contents/Resources/RuneWeb/"
for side in 16 32 128 256 512; do
    for scale in 1 2; do
        suffix=""
        if [ "$scale" = 2 ]; then suffix="@2x"; fi
        cp "platforms/mac/icon/icon-$side@${scale}x.png" "$stage/Sakina.iconset/icon_${side}x${side}${suffix}.png"
    done
done
iconutil -c icns "$stage/Sakina.iconset" -o "$app/Contents/Resources/Sakina.icns"
cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>org.sakina.workspace.rune</string>
<key>CFBundleURLTypes</key><array><dict><key>CFBundleURLSchemes</key><array><string>sakina-rune</string></array></dict></array>
<key>CFBundleName</key><string>Sakina Rune</string>
<key>CFBundleExecutable</key><string>Sakina</string>
<key>CFBundleIconFile</key><string>Sakina.icns</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>0.70</string>
<key>CFBundleVersion</key><string>1</string>
<key>LSMinimumSystemVersion</key><string>14.0</string>
<key>NSMicrophoneUsageDescription</key><string>Use the microphone when you choose Dictate in Quick note.</string>
<key>NSSpeechRecognitionUsageDescription</key><string>Turn speech into text on this Mac for your quick note.</string>
<key>NSContactsUsageDescription</key><string>Search names and organizations and show connections in your graph. Save organization changes when you choose. You can also look up individual cards and match email addresses or numbers.</string>
<key>NSAppleEventsUsageDescription</key><string>Search unlocked notes, preview attachments and save edits you make in Sakina. A separate Mail request checks dates, senders and direct recipients in Sent Mail.</string>
<key>NSCalendarsFullAccessUsageDescription</key><string>Search events from the past and next year, connect people and places, plan your day and save event title changes you make.</string>
<key>NSRemindersFullAccessUsageDescription</key><string>Search all lists, show unfinished reminders in Tasks and save changes to titles and completion when you choose.</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
plutil -lint "$app/Contents/Info.plist"
# Default releases never package a developer's personal client from the environment.
if [[ ${SAKINA_REQUIRE_GOOGLE_CLIENT:-0} = 1 ]]; then
    cargo run --quiet --locked -p sakina-tools --bin embed-google-client -- "$SAKINA_GOOGLE_CLIENT_FILE" "$app/Contents/Resources/SakinaGoogleClient.json"
else
    echo "Google sign-in requires a personal Desktop client in this build." >&2
fi
if [[ ${SAKINA_INCLUDE_MODELS:-1} = 1 ]]; then
    SRCROOT="$PWD" TARGET_BUILD_DIR="$stage" CONTENTS_FOLDER_PATH="Sakina Rune.app/Contents" UNLOCALIZED_RESOURCES_FOLDER_PATH="Sakina Rune.app/Contents/Resources" ARCHS=arm64 bash scripts/embed-local-model.sh
fi
if [[ ${SAKINA_INCLUDE_SIGNAL:-1} = 1 ]]; then
    SRCROOT="$PWD" TARGET_BUILD_DIR="$stage" CONTENTS_FOLDER_PATH="Sakina Rune.app/Contents" ARCHS=arm64 bash scripts/embed-signal.sh
fi
scripts/rune-widget.sh mac "$app"
# Render before sandbox signing, since the build output is outside the app container.
"${CARGO_TARGET_DIR:-target}/debug/sakina-app" --scene example --snap "$stage/Today.png"
# Keep Mail automation out of the shared model-test entitlements.
# Mail's compose access group does not cover reading the Sent mailbox.
rights="$stage/Sakina.entitlements"
cp platforms/mac/Sakina.entitlements "$rights"
# Only the Desktop client definition. Never request the gws token store or its directory.
/usr/libexec/PlistBuddy -c 'Add :com.apple.security.temporary-exception.files.home-relative-path.read-only: string /.config/gws/client_secret.json' "$rights"
/usr/libexec/PlistBuddy -c 'Add :com.apple.security.device.audio-input bool true' "$rights"
/usr/libexec/PlistBuddy -c 'Add :com.apple.security.automation.apple-events bool true' "$rights"
/usr/libexec/PlistBuddy -c 'Add :com.apple.security.temporary-exception.apple-events array' "$rights"
/usr/libexec/PlistBuddy -c 'Add :com.apple.security.temporary-exception.apple-events:0 string com.apple.mail' "$rights"
/usr/libexec/PlistBuddy -c 'Add :com.apple.security.temporary-exception.apple-events:1 string com.apple.Notes' "$rights"
plutil -lint "$rights"
codesign --sign "${EXPANDED_CODE_SIGN_IDENTITY:--}" --entitlements "$rights" "$app"
codesign --verify --deep --strict "$app"
test -s "$stage/Today.png"
echo "$app"
