#!/usr/bin/env bash
# Entrypoint shared by local builds and the Mac verification runner.
set -euo pipefail
cd "$(dirname "$0")/.."
exec python3 platforms/ios/bundle.py "$@"
