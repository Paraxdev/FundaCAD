#!/usr/bin/env bash
# Packs the release build into FundaCAD 2's AppImage.
# Usage: build-appimage.sh <fundacad-app> <fundacad-engine> <fundacad-mcp> <out.AppImage>
# The tools in packaging/fc2/appimage-tools.sha256 are fetched into $TOOLS (default a temp dir).
set -euo pipefail

[ $# -eq 4 ] || { echo "usage: $0 <fundacad-app> <fundacad-engine> <fundacad-mcp> <out.AppImage>" >&2; exit 2; }
for b in "$1" "$2" "$3"; do test -x "$b" || { echo "$b is not an executable" >&2; exit 1; }; done
app=$(realpath "$1")
engine=$(realpath "$2")
mcp=$(realpath "$3")
out=$(realpath -m "$4")
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
id=dev.fundacad.Experimental
tools=${TOOLS:-$(mktemp -d)}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
arch=$(uname -m)
case "$arch" in x86_64 | aarch64) ;; *) echo "no AppImage tools for $arch" >&2; exit 1 ;; esac

pins=$(grep -v -e '^#' -e '^[[:space:]]*$' "$here/appimage-tools.sha256" | grep -E "^[0-9a-f]+  [^ ]+-$arch(\.AppImage)?  ")
mkdir -p "$tools"
while read -r sha file url; do
  [ -f "$tools/$file" ] || curl -fsSL --retry 5 --retry-all-errors --retry-delay 10 -o "$tools/$file" "$url"
done <<< "$pins"
(cd "$tools" && awk '{ print $1 "  " $2 }' <<< "$pins" | sha256sum -c --strict --quiet -)
chmod +x "$tools"/*.AppImage

appdir="$work/AppDir"
install -Dm644 "$here/$id.metainfo.xml" "$appdir/usr/share/metainfo/$id.appdata.xml"
cp "$repo/crates/fundacad-app/assets/brand/fundacad-mark.svg" "$work/$id.svg"
install -Dm644 "$repo/LICENSE" "$appdir/usr/share/licenses/$id/LICENSE"
install -Dm644 "$here/$id.mime.xml" "$appdir/usr/share/mime/packages/$id.xml"

# linuxdeploy copies in what the binaries link beyond its excludelist, which
# keeps out glibc, the GPU, Vulkan and X11 core stack a desktop always has.
# Extract and run, so neither tool needs FUSE on the build machine.
export APPIMAGE_EXTRACT_AND_RUN=1
(cd "$work" && "$tools/linuxdeploy-$arch.AppImage" --appdir "$appdir" \
  -e "$app" -e "$engine" -e "$mcp" \
  -d "$here/$id.desktop" -i "$work/$id.svg")

# The app finds the engine and the MCP server beside its own executable.
for b in fundacad-app fundacad-engine fundacad-mcp; do
  test -x "$appdir/usr/bin/$b" || { echo "$b is missing from the AppDir" >&2; exit 1; }
done
echo "bundled libraries:"
ls "$appdir/usr/lib" 2>/dev/null || echo "  none"

mkdir -p "$(dirname "$out")"
ARCH=$arch "$tools/appimagetool-$arch.AppImage" --no-appstream --runtime-file "$tools/runtime-$arch" "$appdir" "$out"
