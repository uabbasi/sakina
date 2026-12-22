#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
id=${1:?Pass the UDID of a disposable booted simulator}
dir="${CARGO_TARGET_DIR:-target}"
legacy=${2:-}
if [[ -z "$legacy" ]]; then
  xcodebuild -project Sakina.xcodeproj -scheme Sakina-iPhone -destination "platform=iOS Simulator,id=$id" -derivedDataPath "$dir/legacy" build
  legacy="$dir/legacy/Build/Products/Debug-iphonesimulator/Sakina-iPhone.app"
fi
exec python3 platforms/ios/rehearsal/run.py "$id" "$legacy" --target "$dir"
