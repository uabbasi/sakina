#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
id=${1:?Pass the UDID of a disposable, booted iPhone simulator}
dir="${CARGO_TARGET_DIR:-target}/rune-ios-test"
mkdir -p "$dir"
cp -R platforms/ios/smoke "$dir/"
xcrun simctl install "$id" "${CARGO_TARGET_DIR:-target}/ios/sim/debug/SakinaRune.app"
xcodegen generate --spec "$dir/smoke/project.yml"
xcodebuild -project "$dir/smoke/RuneSmoke.xcodeproj" -scheme RuneSmoke -destination "platform=iOS Simulator,id=$id" -derivedDataPath "$dir/derived" -parallel-testing-enabled NO test
