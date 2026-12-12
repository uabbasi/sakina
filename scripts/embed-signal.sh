#!/bin/bash
set -euo pipefail

case " ${ARCHS:-$(uname -m)} " in
    *" arm64 "*) ;;
    *) exit 0 ;;
esac
version=0.14.10
cache="$SRCROOT/.build/signal-cli-$version"
contents="$TARGET_BUILD_DIR/$CONTENTS_FOLDER_PATH"
runtime="$contents/PlugIns/SakinaSignal.jre"
resources="$contents/Resources/Signal"
native="$contents/Frameworks/Signal"
identity="${EXPANDED_CODE_SIGN_IDENTITY:--}"
mkdir -p "$cache" "$runtime" "$resources" "$native"
fetch() {
    local archive="$cache/$1" sha="$2" url="$3" part
    if [[ ! -f "$archive" ]]; then
        part=$(mktemp "$cache/download.XXXXXX")
        curl --fail --location --proto '=https' --proto-redir '=https' --retry 2 "$url" -o "$part"
        printf '%s  %s\n' "$sha" "$part" | shasum -a 256 -c -
        mv "$part" "$archive"
    fi
    printf '%s  %s\n' "$sha" "$archive" | shasum -a 256 -c -
}
fetch distribution.tar.gz 706a57d9faae7525cf732936efdabf210146e3c83f9e8ae7e4e62f5946121c33 \
    "https://github.com/AsamK/signal-cli/releases/download/v$version/signal-cli-$version.tar.gz"
fetch jre.tar.gz 70adbb3ce5cf924c8b60dd84272fdd5fba6d021014aa0c1f5cf66a198bd270c5 \
    'https://github.com/adoptium/temurin25-binaries/releases/download/jdk-25.0.5.1%2B2/OpenJDK25U-jre_aarch64_mac_hotspot_25.0.5.1_2.tar.gz'
fetch source.tar.gz 731ae50153fb628d3dee44da00267aa20ad0c8e655d90aeb6a6bc9f84109acc3 \
    "https://codeload.github.com/AsamK/signal-cli/tar.gz/refs/tags/v$version"

tar -xzf "$cache/jre.tar.gz" --strip-components 1 -C "$runtime"
tar -xzf "$cache/distribution.tar.gz" --strip-components 1 -C "$resources" "signal-cli-$version/lib"
tar -xOf "$cache/source.tar.gz" "signal-cli-$version/LICENSE" > "$resources/LICENSE"
cp "$cache/source.tar.gz" "$resources/signal-cli-source.tar.gz"
find "$runtime/Contents/Home/bin" -type f ! -name java -delete

# Load signed JNI libraries from the app bundle. The default loaders extract executable code to a writable temp folder.
client="$resources/lib/libsignal-client-0.106.1.jar"
sqlite="$resources/lib/sqlite-jdbc-3.54.1.0.jar"
unzip -p "$client" libsignal_jni_aarch64.dylib > "$native/libsignal_jni.dylib"
unzip -p "$sqlite" org/sqlite/native/Mac/aarch64/libsqlitejdbc.dylib > "$native/libsqlitejdbc.dylib"
zip -dq "$client" 'libsignal_jni_*.dylib' 'libsignal_jni_*.so' 'signal_jni_*.dll'
zip -dq "$sqlite" 'org/sqlite/native/*'
for library in "$native/"*.dylib; do codesign --force --sign "$identity" --options runtime "$library"; done
find "$runtime/Contents/Home/lib" -type f \( -name '*.dylib' -o -name jspawnhelper -o -name jexec \) \
    -exec codesign --force --sign "$identity" --options runtime {} \;
entitlements="$SRCROOT/scripts/signal-helper.entitlements"
if [[ "$identity" == "-" ]]; then
    # Ad hoc previews have no team ID for macOS to compare across their signed JVM libraries.
    preview=$(mktemp "$cache/preview-entitlements.XXXXXX")
    trap 'rm -f "$preview"' EXIT
    cp "$entitlements" "$preview"
    /usr/libexec/PlistBuddy -c 'Add :com.apple.security.cs.disable-library-validation bool true' "$preview"
    entitlements="$preview"
fi
codesign --force --sign "$identity" --options runtime --entitlements "$entitlements" "$runtime/Contents/Home/bin/java"
codesign --force --sign "$identity" --options runtime "$runtime"
codesign --verify --deep --strict "$runtime"
printf '%s\n' "signal-cli $version (GPL-3.0); corresponding source: signal-cli-source.tar.gz" \
    'libsignal source: https://github.com/signalapp/libsignal/tree/v0.106.1' \
    'Eclipse Temurin 25.0.5.1+2: https://github.com/adoptium/jdk25u' \
    'Java license notices: SakinaSignal.jre/Contents/Home/legal' > "$resources/version.txt"
