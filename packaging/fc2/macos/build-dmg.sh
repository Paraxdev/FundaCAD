#!/usr/bin/env bash
# Packs the release build into FundaCAD 2.app and a .dmg, signed ad hoc so Apple silicon runs it.
# Usage: build-dmg.sh <fundacad-app> <fundacad-engine> <fundacad-mcp> <version> <out.dmg> [out.app.tar.gz]
# The optional .app.tar.gz holds the same app at its top, what the in-app updater unpacks.
# Needs rsvg-convert (librsvg) for the icon, plus macOS's own sips, iconutil, codesign and hdiutil.
set -euo pipefail

[ $# -eq 5 ] || [ $# -eq 6 ] || { echo "usage: $0 <fundacad-app> <fundacad-engine> <fundacad-mcp> <version> <out.dmg> [out.app.tar.gz]" >&2; exit 2; }
for b in "$1" "$2" "$3"; do test -x "$b" || { echo "$b is not an executable" >&2; exit 1; }; done
version=$4
out=$5
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../../.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

stage="$work/dmg"
app="$stage/FundaCAD 2.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
# The app finds the engine and the MCP server beside its own executable.
cp "$1" "$2" "$3" "$app/Contents/MacOS/"
cp "$repo/LICENSE" "$app/Contents/Resources/"
# The bundle versions take numbers only, so 2.0.0-indev.0 is 2.0.0 there and whole in FundaCADVersion.
sed -e "s/@VERSION@/$version/g" -e "s/@SHORT_VERSION@/${version%%-*}/g" "$here/Info.plist" > "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"

set="$work/FundaCAD.iconset"
mkdir -p "$set"
rsvg-convert -w 1024 -h 1024 -a "$repo/crates/fundacad-app/assets/brand/fundacad-mark.svg" -o "$work/icon.png"
for s in 16 32 128 256 512; do
  sips -z $s $s "$work/icon.png" --out "$set/icon_${s}x${s}.png" >/dev/null
  sips -z $((s * 2)) $((s * 2)) "$work/icon.png" --out "$set/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$set" -o "$app/Contents/Resources/FundaCAD.icns"

for b in fundacad-engine fundacad-mcp fundacad-app; do
  codesign --force --sign - "$app/Contents/MacOS/$b"
done
codesign --force --sign - "$app"
codesign --verify --strict --verbose=2 "$app"

if [ $# -eq 6 ]; then
  mkdir -p "$(dirname "$6")"
  COPYFILE_DISABLE=1 tar -czf "$6" -C "$stage" "$(basename "$app")"
fi

ln -s /Applications "$stage/Applications"
mkdir -p "$(dirname "$out")"
rm -f "$out"
hdiutil create -volname "FundaCAD 2" -srcfolder "$stage" -fs HFS+ -format UDZO -ov "$out"
hdiutil verify "$out"
