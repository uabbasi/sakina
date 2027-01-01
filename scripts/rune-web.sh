#!/bin/bash
# Build the browser UI separately so native clients never pull in a browser runtime.
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ ${1:-} == --mac ]]; then
    app="$HOME/Applications/Sakina Rune.app"
    [[ $# == 1 && -d "$app/Contents/Resources/RuneWeb" ]] || {
        echo "Install the Mac build with browser support in ~/Applications first." >&2
        exit 1
    }
    # Launch through macOS so Apple Events use Sakina's existing permission.
    umask 077
    reply=$(mktemp)
    trap 'rm -f "$reply"' EXIT
    open -ng "$app" --stdout "$reply" --env SAKINA_DESKTOP_SESSION=1 --args --browser-server
    for ((i=0; i<100; i++)); do
        if [[ -s "$reply" ]]; then
            url=$(jq -er '.url | select(startswith("http://127.0.0.1:"))' "$reply")
            open "$url"
            echo "Sakina opened in your browser. Close the tab to end access after three minutes."
            exit 0
        fi
        sleep 0.1
    done
    echo "Couldn’t start browser access. Check your installed Mac build and workspace." >&2
    exit 1
fi
out="${CARGO_TARGET_DIR:-target}"
site="$out/rune-web"
if ! command -v wasm-bindgen >/dev/null; then
    export PATH="$out/web-tools/bin:$PATH"
    if ! command -v wasm-bindgen >/dev/null; then
        cargo install --locked --root "$out/web-tools" wasm-bindgen-cli --version 0.2.130
    fi
fi
cargo build --locked -p sakina-web-ui --target wasm32-unknown-unknown --release
wasm-bindgen --target web --no-typescript --remove-name-section --out-dir "$site" --out-name sakina \
    "$out/wasm32-unknown-unknown/release/sakina_web_ui.wasm"
cp crates/sakina-web-ui/boot.js "$site/boot.js"
bun build --target=browser "$site/boot.js" --outfile="$site/client.js"
cargo build --locked -p sakina-cli
if [[ $# -gt 0 ]]; then
    exec "$out/debug/sakina" "$@" serve --rune-dir "$site"
fi
