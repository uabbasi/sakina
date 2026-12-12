#!/bin/bash
set -euo pipefail

# Called by Xcode. The preview ships the inference engine; users choose whether
# to download the weights. Intel builds retain the passage and hosted options.
case " ${ARCHS:-$(uname -m)} " in
    *" arm64 "*) ;;
    *) exit 0 ;;
esac

root="${SRCROOT:?}"
tag=b6500
cache="$root/.build/llama-$tag"
source_dir="$cache/source"
archive="$cache/source.tar.gz"
sha=f2a188b194f25178460eecda7a7619b34d0b53421588faa2e6f0287a96674f28
mkdir -p "$cache"
if [[ ! -f "$source_dir/.sakina-$sha" ]]; then
    if [[ ! -f "$archive" ]]; then
        part=$(mktemp "$cache/download.XXXXXX")
        trap 'rm -f "$part"' EXIT
        curl --fail --location --proto '=https' --proto-redir '=https' --retry 2 \
            "https://codeload.github.com/ggml-org/llama.cpp/tar.gz/refs/tags/$tag" -o "$part"
        echo "$sha  $part" | shasum -a 256 -c -
        mv "$part" "$archive"
    fi
    echo "$sha  $archive" | shasum -a 256 -c -
    mkdir -p "$source_dir"
    tar -xzf "$archive" -C "$source_dir" --strip-components=1
    touch "$source_dir/.sakina-$sha"
fi

export PATH="$PATH:/opt/homebrew/bin:/usr/local/bin"
# Upstream probes Git from its source directory. Keep Sakina's revision out
# of the helper's version information when building from a release archive.
export GIT_CEILING_DIRECTORIES="$cache"
cmake -S "$source_dir" -B "$cache/build" -DCMAKE_BUILD_TYPE=Release \
    -DCMAKE_OSX_DEPLOYMENT_TARGET=14.0 -DCMAKE_OSX_ARCHITECTURES=arm64 \
    -DBUILD_SHARED_LIBS=OFF -DGGML_NATIVE=OFF -DGGML_OPENMP=OFF \
    -DGGML_METAL=OFF -DGGML_ACCELERATE=ON -DGGML_BLAS=ON -DGGML_BLAS_VENDOR=Apple \
    -DLLAMA_CURL=OFF -DLLAMA_BUILD_TESTS=OFF -DLLAMA_BUILD_EXAMPLES=OFF \
    -DLLAMA_BUILD_SERVER=OFF -DLLAMA_BUILD_TOOLS=ON
cmake --build "$cache/build" --target llama-cli --parallel 4

helper="$TARGET_BUILD_DIR/$CONTENTS_FOLDER_PATH/Helpers/llama-completion"
notices="$TARGET_BUILD_DIR/$UNLOCALIZED_RESOURCES_FOLDER_PATH/llama-licenses"
mkdir -p "$(dirname "$helper")" "$notices"
install -m 755 "$cache/build/bin/llama-cli" "$helper"
codesign --force --sign "${EXPANDED_CODE_SIGN_IDENTITY:--}" --options runtime \
    --entitlements "$root/scripts/model-helper.entitlements" "$helper"
cp "$source_dir/LICENSE" "$source_dir"/licenses/LICENSE-* "$notices"
printf '%s\n' "llama.cpp $tag" "Source archive SHA-256: $sha" > "$notices/version.txt"
