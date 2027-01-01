#!/usr/bin/env bash
# Packs the release build into a .deb and an .rpm for the machine's architecture.
# Usage: build-linux-packages.sh <fundacad-app> <fundacad-engine> <fundacad-mcp> <version> <out-dir>
# Needs dpkg-dev for dpkg-shlibdeps and rpm for rpmbuild. Writes fundacad-2-experimental-linux-<x64|arm64>.{deb,rpm}.
set -euo pipefail

[ $# -eq 5 ] || { echo "usage: $0 <fundacad-app> <fundacad-engine> <fundacad-mcp> <version> <out-dir>" >&2; exit 2; }
for b in "$1" "$2" "$3"; do test -x "$b" || { echo "$b is not an executable" >&2; exit 1; }; done
# Both formats sort a tilde before the release, so 2.0.0~indev.0 comes before 2.0.0.
version=${4//-/\~}
outdir=$(realpath -m "$5")
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
id=dev.fundacad.Experimental
name=fundacad-2-experimental
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
case "$(uname -m)" in
  x86_64) deb_arch=amd64 rpm_arch=x86_64 short=x64 ;;
  aarch64) deb_arch=arm64 rpm_arch=aarch64 short=arm64 ;;
  *) echo "unknown architecture $(uname -m)" >&2; exit 1 ;;
esac

root="$work/root"
# GNOME runs the thumbnailer in a sandbox that holds /usr and no /opt.
lib="/usr/lib/$name"
icon_sizes="16 24 32 48 64 128 256 512"
# The app finds the engine and the MCP server beside its own executable.
install -Dm755 "$1" "$root$lib/fundacad-app"
install -Dm755 "$2" "$root$lib/fundacad-engine"
install -Dm755 "$3" "$root$lib/fundacad-mcp"
install -Dm644 "$repo/LICENSE" "$root/usr/share/doc/$name/copyright"
install -Dm644 "$here/$id.metainfo.xml" "$root/usr/share/metainfo/$id.metainfo.xml"
install -Dm644 "$repo/crates/fundacad-app/assets/brand/fundacad-mark.svg" "$root/usr/share/icons/hicolor/scalable/apps/$id.svg"
for s in $icon_sizes; do
  install -Dm644 "$repo/crates/fundacad-app/assets/brand/icons/fundacad-$s.png" "$root/usr/share/icons/hicolor/${s}x${s}/apps/$id.png"
done
# The desktop's own triggers rebuild the MIME database and icon cache from these.
install -Dm644 "$here/$id.mime.xml" "$root/usr/share/mime/packages/$id.xml"
install -d "$root/usr/share/thumbnailers"
sed "s|fundacad-app|$lib/fundacad-app|g" "$here/$id.thumbnailer" > "$root/usr/share/thumbnailers/$id.thumbnailer"
install -d "$root/usr/share/applications" "$root/usr/bin"
sed "s|^Exec=fundacad-app|Exec=$lib/fundacad-app|" "$here/$id.desktop" > "$root/usr/share/applications/$id.desktop"
ln -s "$lib/fundacad-app" "$root/usr/bin/$name"
size=$(du -sk "$root" | cut -f1)
mkdir -p "$outdir"

# dpkg-shlibdeps reads the package name from a debian/control beside it.
mkdir -p "$work/shlibs/debian"
printf 'Source: %s\n\nPackage: %s\nArchitecture: any\n' "$name" "$name" > "$work/shlibs/debian/control"
depends=$(cd "$work/shlibs" && dpkg-shlibdeps -O "$root$lib/fundacad-app" "$root$lib/fundacad-engine" "$root$lib/fundacad-mcp" \
  | sed -n 's/^shlibs:Depends=//p')
[ -n "$depends" ] || { echo "dpkg-shlibdeps found no dependencies" >&2; exit 1; }

deb="$work/deb"
cp -a "$root" "$deb"
mkdir -p "$deb/DEBIAN"
cat > "$deb/DEBIAN/control" <<CTL
Package: $name
Version: $version
Architecture: $deb_arch
Maintainer: FundaCAD <29353794+Paraxdev@users.noreply.github.com>
Installed-Size: $size
Depends: $depends
Recommends: libvulkan1, libwayland-client0, libwayland-cursor0, libxkbcommon-x11-0, libx11-xcb1, libxcb1, libgl1, libegl1
Section: graphics
Priority: optional
Homepage: https://fundacad.dev/
Description: FundaCAD 2 experimental, parametric CAD for 3D printing
 Unfinished preview of FundaCAD 2, the native app with its geometry engine
 and MCP server. Features are missing or broken, keep backups of your parts.
CTL
dpkg-deb --root-owner-group --build "$deb" "$outdir/$name-linux-$short.deb"
dpkg-deb --info "$outdir/$name-linux-$short.deb"

top="$work/rpm"
mkdir -p "$top/SPECS"
cat > "$top/SPECS/$name.spec" <<SPEC
Name: $name
Version: $version
Release: 1
Summary: FundaCAD 2 experimental, parametric CAD for 3D printing
License: AGPL-3.0-only
URL: https://fundacad.dev/
AutoReqProv: yes
# Loaded at run time, so AutoReq does not see them.
Recommends: (vulkan-loader or libvulkan1), libwayland-client, libwayland-cursor, libxkbcommon-x11, libX11-xcb, libxcb, libglvnd-egl

%description
Unfinished preview of FundaCAD 2, the native app with its geometry engine
and MCP server. Features are missing or broken, keep backups of your parts.

%install
mkdir -p %{buildroot} && cp -a "$root/." %{buildroot}/

%files
$lib
/usr/bin/$name
/usr/share/applications/$id.desktop
/usr/share/icons/hicolor/scalable/apps/$id.svg
$(for s in $icon_sizes; do echo "/usr/share/icons/hicolor/${s}x${s}/apps/$id.png"; done)
/usr/share/mime/packages/$id.xml
/usr/share/thumbnailers/$id.thumbnailer
/usr/share/metainfo/$id.metainfo.xml
%doc /usr/share/doc/$name/copyright
SPEC
# Stripping or a debuginfo package would rewrite the release binaries.
rpmbuild -bb --define "_topdir $top" --define "debug_package %{nil}" --define "__strip /bin/true" \
  --define "_build_id_links none" --target "$rpm_arch" "$top/SPECS/$name.spec"
cp "$top/RPMS/$rpm_arch/$name-$version-1.$rpm_arch.rpm" "$outdir/$name-linux-$short.rpm"
rpm -qpR "$outdir/$name-linux-$short.rpm"
