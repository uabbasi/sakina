#!/bin/bash
# Reuse the existing WidgetKit extension in a separate preview namespace.
set -euo pipefail
cd "$(dirname "$0")/.."
case "$1" in
  sim) sdk=iphonesimulator; target=DaybookWidget-iPhone; parent=org.sakina.workspace.iphone.rune; dest="$2/PlugIns" ;;
  mac) sdk=macosx; target=DaybookWidget-Mac; parent=org.sakina.workspace.rune; dest="$2/Contents/PlugIns" ;;
  *) exit 2 ;;
esac
out="$PWD/target/widget-$sdk"
mkdir -p "$out" "$dest"
xcodebuild -quiet -project Sakina.xcodeproj -target "$target" -configuration Debug -sdk "$sdk" \
  SYMROOT="$out/products" OBJROOT="$out/build" CONFIGURATION_BUILD_DIR="$out" \
  PRODUCT_BUNDLE_IDENTIFIER="$parent.timer" SWIFT_ACTIVE_COMPILATION_CONDITIONS=SAKINA_RUNE \
  MARKETING_VERSION=0.70 CURRENT_PROJECT_VERSION=1 ARCHS=arm64 CODE_SIGNING_ALLOWED=NO build
ext="$dest/$target.appex"
ditto "$out/$target.appex" "$ext"
if [[ $1 = sim ]]; then
  codesign --force --sign - --entitlements platforms/ios/RuneTimer.entitlements "$ext"
else
  codesign --force --sign - --entitlements Widgets/Mac.entitlements "$ext"
fi
codesign --verify --strict "$ext"
