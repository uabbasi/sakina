#!/usr/bin/env bash
# Entrypoint shared by local builds and the Mac verification runner.
set -euo pipefail
cd "$(dirname "$0")/.."
exec cargo run --quiet --locked -p sakina-tools --bin ios -- "$@"
