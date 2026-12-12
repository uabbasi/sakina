#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."

if [[ $# -eq 1 && "$1" == "--next" ]]; then
    python3 - <<'PYVERSION'
from pathlib import Path
import re
import subprocess

spec = Path("project.yml")
original = spec.read_text()
version = re.compile(r'(?m)^([ \t]*MARKETING_VERSION: )"(\d+)\.(\d{2})"$')
build = re.compile(r'(?m)^([ \t]*CURRENT_PROJECT_VERSION: )(\d+)$')
versions = {(major, minor) for _, major, minor in version.findall(original)}
builds = {number for _, number in build.findall(original)}
if len(versions) != 1 or len(builds) != 1:
    raise SystemExit('Expected matching Apple app versions such as "0.65" and a shared integer build number in project.yml.')

def next_version(match):
    hundredths = int(match[2]) * 100 + int(match[3]) + 1
    return f'{match[1]}"{hundredths // 100}.{hundredths % 100:02d}"'

updated = build.sub(lambda m: f"{m[1]}{int(m[2]) + 1}", version.sub(next_version, original))
spec.write_text(updated)
try:
    subprocess.run(["xcodegen", "generate"], check=True)
except (OSError, subprocess.CalledProcessError):
    spec.write_text(original)
    raise
PYVERSION
elif [[ $# -ne 0 ]]; then
    echo "Usage: $0 [--next]" >&2
    exit 2
fi

# A clean product ensures Xcode signs changes to embedded SwiftPM resources.
xcodebuild -jobs 2 -project Sakina.xcodeproj -scheme Sakina -configuration Release \
  -destination 'platform=macOS' -derivedDataPath .build/preview \
  SAKINA_PREVIEW_APP_ID=org.sakina.workspace.preview.v05 clean build

app=.build/preview/Build/Products/Release/Sakina.app
codesign --verify --deep --strict "$app"
worker="$app/Contents/XPCServices/HermesMeetingWorker.xpc"
codesign --display --entitlements - --xml "$worker" 2>/dev/null | /usr/bin/python3 -c '
import plistlib, sys
grants = plistlib.loads(sys.stdin.buffer.read())
if grants != {"com.apple.security.app-sandbox": True}:
    sys.exit("The meeting worker must have its own sandbox with no additional access.")
'
version=$(/usr/libexec/PlistBuddy -c 'Print CFBundleShortVersionString' "$app/Contents/Info.plist")
temp_dir=$(mktemp -d .build/dmg.XXXXXX)
trap 'rm -rf "$temp_dir"' EXIT
mkdir "$temp_dir/volume"
ditto "$app" "$temp_dir/volume/Sakina.app"
# A release operator can supply an independently registered Desktop OAuth client.
# Only the installed client fields are copied into the distributable.
if [[ -n "${SAKINA_GOOGLE_CLIENT_FILE:-}" ]]; then
    staged_app="$temp_dir/volume/Sakina.app"
    /usr/bin/python3 - "$SAKINA_GOOGLE_CLIENT_FILE" "$staged_app/Contents/Resources/SakinaGoogleClient.json" <<'PYCONFIG'
import json
import sys
from pathlib import Path

with Path(sys.argv[1]).open("rb") as source:
    raw = source.read(65_537)
if len(raw) > 65_536:
    raise SystemExit("Google desktop client file is too large")
client = json.loads(raw).get("installed", {})
identifier = client.get("client_id")
if not isinstance(identifier, str) or not identifier.endswith(".apps.googleusercontent.com"):
    raise SystemExit("Expected a Google Desktop app client file")
fields = {key: client[key] for key in ("client_id", "client_secret") if key in client}
if any(not isinstance(value, str) or not value or len(value) > 512 for value in fields.values()):
    raise SystemExit("Invalid Google desktop client fields")
Path(sys.argv[2]).write_text(json.dumps({"installed": fields}), encoding="utf-8")
PYCONFIG
    codesign --force --sign - --preserve-metadata=identifier,entitlements,flags,runtime "$staged_app"
    codesign --verify --deep --strict "$staged_app"
fi
ln -s /Applications "$temp_dir/volume/Applications"
hdiutil create -volname "Sakina $version" -fs HFS+ -format UDZO \
  -srcfolder "$temp_dir/volume" "$temp_dir/preview.dmg"
hdiutil verify "$temp_dir/preview.dmg"
output=".build/Sakina-$version-Preview.dmg"
mv "$temp_dir/preview.dmg" "$output"
echo "$output"
