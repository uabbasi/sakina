#!/usr/bin/env bash
# Reproducible, account-free validation. Only synthetic scenes and temporary stores.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo fmt --all --check
# Keep native text alignment, button semantics and focus behavior in one place.
if grep -rnE --include='*.rs' --exclude='controls.rs' 'text_input[[:space:]]*\(|\.role\("button"\)' crates/sakina-app/src; then
    echo "Use the shared fields and buttons in ui/controls.rs." >&2
    exit 1
fi
# Headless scenes bypass the desktop picker, even when the native backend is missing.
cargo tree --locked -p sakina-app -e normal --prefix none -f '{p} {f}' |
    grep -E '^rune-shell .*native-file-dialog' >/dev/null || {
        echo "Enable Rune's native-file-dialog feature for Sakina file pickers." >&2
        exit 1
    }
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --locked --all-features
python3 scripts/test-google-client.py
python3 scripts/test-sakina-study.py
python3 -m unittest discover -s platforms/ios
cargo run --quiet --locked -p sakina-model --example check_records -- examples/ontology/study.json
cargo run --quiet --locked -p sakina-modules --example validate -- examples/modules/*.json
cargo run --quiet --locked -p sakina-model --example vocabulary | diff -u docs/vocabulary.json -
cargo run --quiet --locked -p sakina-modules --example schema | diff -u docs/module.schema.json -
output="${CARGO_TARGET_DIR:-target}/rune-tests"
mkdir -p "$output"
cargo run --quiet --locked -p sakina-app -- --scene example --snap "$output/Today.png"
test -s "$output/Today.png"
cargo run --quiet --locked -p sakina-app -- --scene welcome --snap "$output/Welcome.png"
test -s "$output/Welcome.png"
cargo run --quiet --locked -p sakina-cli -- --example check
cargo run --quiet --locked -p sakina-app -- --scene knowledge --snap "$output/Knowledge.png"
test -s "$output/Knowledge.png"
for scene in library pace folio launch-day campus people writing; do
    cargo run --quiet --locked -p sakina-app -- --scene "$scene" --snap "$output/$scene.png"
    test -s "$output/$scene.png"
done
for scene in library folio campus people tour-day tour-person tour-graph tour-sources; do
    cargo run --quiet --locked -p sakina-app -- --scene "$scene" --size 393x852 --snap "$output/phone-$scene.png"
    test -s "$output/phone-$scene.png"
done
