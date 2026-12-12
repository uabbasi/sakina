#!/bin/bash
set -euo pipefail

root="${SRCROOT:?}"
runtime="$TARGET_BUILD_DIR/$CONTENTS_FOLDER_PATH/Helpers/Hermes"
resources="$TARGET_BUILD_DIR/$UNLOCALIZED_RESOURCES_FOLDER_PATH/HermesPython"

case " ${ARCHS:-$(uname -m)} " in
    *" arm64 "*) ;;
    *) rm -rf "$runtime" "$resources"; exit 0 ;;
esac

release=20261123
version=3.13.18
sha=6f29443dc8cf05706be901e87e0c19087a051a0b027af23e6f6ccc3348890a4d
cache="$root/.build/hermes-python-$version-$release"
archive="$cache/source.tar.zst"
url="https://github.com/astral-sh/python-build-standalone/releases/download/$release/cpython-$version%2B$release-aarch64-apple-darwin-pgo%2Blto-full.tar.zst"
mkdir -p "$cache"
if [[ ! -f "$archive" ]]; then
    part=$(mktemp "$cache/download.XXXXXX")
    trap 'rm -f "$part"' EXIT
    curl --fail --location --proto '=https' --proto-redir '=https' --retry 2 "$url" -o "$part"
    printf '%s  %s\n' "$sha" "$part" | shasum -a 256 -c -
    mv "$part" "$archive"
fi
printf '%s  %s\n' "$sha" "$archive" | shasum -a 256 -c -

rm -rf "$runtime" "$resources"
mkdir -p "$runtime/bin" "$resources/lib"
python="$runtime/bin/python3"
tar -xOf "$archive" python/install/bin/python3.13 > "$python"
chmod 755 "$python"
xcrun strip -x "$python"
tar -xf "$archive" -C "$resources" --strip-components 1 python/licenses
tar -xf "$archive" -C "$resources/lib" --strip-components 3 \
    --exclude '*/__pycache__' --exclude '*/site-packages' --exclude '*/ensurepip' \
    --exclude '*/config-3.13-darwin' --exclude '*/idlelib' --exclude '*/test' \
    --exclude '*/tkinter' --exclude '*/turtledemo' --exclude '*/venv' --exclude '*.so' \
    python/install/lib/python3.13
# Keep Python's relative library path and put the actual data in Resources for signing.
ln -s ../../Resources/HermesPython/lib "$runtime/lib"
codesign --force --sign "${EXPANDED_CODE_SIGN_IDENTITY:--}" --options runtime \
    --entitlements "$root/scripts/model-helper.entitlements" "$python"
codesign --verify --strict "$python"
printf '%s\n' "CPython $version (Astral Python Build Standalone $release)" \
    "Source: https://github.com/astral-sh/python-build-standalone/tree/$release" \
    "Archive: $url" "SHA-256: $sha" > "$resources/version.txt"
