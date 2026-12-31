#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
id=${1:?Pass the UDID of a disposable booted simulator}
dir="${CARGO_TARGET_DIR:-target}"
legacy=${2:-}
if [[ -z "$legacy" ]]; then
  # The 0.65 app is no longer in this tree. Build it from its release tag.
  mkdir -p "$dir/legacy-source"
  git archive v0.65-preview | tar -x -C "$dir/legacy-source"
  xcodebuild -project "$dir/legacy-source/Sakina.xcodeproj" -scheme Sakina-iPhone -destination "platform=iOS Simulator,id=$id" -derivedDataPath "$dir/legacy" build
  legacy="$dir/legacy/Build/Products/Debug-iphonesimulator/Sakina-iPhone.app"
fi
exec cargo run --quiet --locked -p sakina-tools --bin ios-upgrade -- "$id" "$legacy" --target "$dir"
