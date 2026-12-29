#!/bin/bash
# Reuse the existing WidgetKit extension in a separate preview namespace.
set -euo pipefail
cd "$(dirname "$0")/.."
case "$1" in
  sim|device)
    sdk=iphonesimulator
    if [[ $1 = device ]]; then sdk=iphoneos; fi
    target=DaybookWidget-iPhone; parent=org.sakina.workspace.iphone.rune; dest="$2/PlugIns" ;;
  mac) sdk=macosx; target=DaybookWidget-Mac; parent=org.sakina.workspace.rune; dest="$2/Contents/PlugIns" ;;
  *) exit 2 ;;
esac
configuration=${3:-Debug}
out="$PWD/target/widget-$sdk-$configuration"
mkdir -p "$out" "$dest"
xcodebuild -quiet -project Sakina.xcodeproj -target "$target" -configuration "$configuration" -sdk "$sdk" \
  SYMROOT="$out/products" OBJROOT="$out/build" CONFIGURATION_BUILD_DIR="$out" \
  PRODUCT_BUNDLE_IDENTIFIER="$parent.timer" SWIFT_ACTIVE_COMPILATION_CONDITIONS=SAKINA_RUNE \
  MARKETING_VERSION=0.70 CURRENT_PROJECT_VERSION=1 ARCHS=arm64 CODE_SIGNING_ALLOWED=NO build
ext="$dest/$target.appex"
ditto "$out/$target.appex" "$ext"
# On devices bundle.py validates both profiles and signs from the inside out.
if [[ $1 = device ]]; then exit 0; fi
if [[ $1 = sim ]]; then
  codesign --force --sign - --entitlements platforms/ios/RuneTimer.entitlements "$ext"
else
  codesign --force --sign "${EXPANDED_CODE_SIGN_IDENTITY:--}" --entitlements Widgets/Mac.entitlements "$ext"
fi
codesign --verify --strict "$ext"
