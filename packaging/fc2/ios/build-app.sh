#!/usr/bin/env bash
# Builds FundaCAD.app for iOS 15 and later from this checkout, on an Apple silicon Mac with Xcode.
# Usage: build-app.sh <work-dir> <device|simulator> <version> <out dir>
# For a device it is packed as an .ipa without a signature, which whoever installs it has to add. The simulator takes the
# folder as it is. Needs rustup, cmake, rsvg-convert (librsvg) and about 15 GB in <work-dir>.
set -euo pipefail

[ $# -eq 4 ] || { sed -n '2,/^set/{/^set/!s/^# \{0,1\}//p;}' "$0" >&2; exit 2; }
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../../.." && pwd)
mkdir -p "$1" "$4"
work=$(cd "$1" && pwd) kind=$2 out=$(cd "$4" && pwd)
export FUNDACAD_VERSION=$3
. "$here/env.sh" "$kind"

# The system gives the main thread 1 MB, where the window's layout runs. The header's room is for the signature that a
# sideload tool adds.
flags="-C link-arg=-Wl,-stack_size,0x800000 -C link-arg=-Wl,-headerpad,0x1000"
export "CARGO_TARGET_$(echo "$triple" | tr a-z- A-Z_)_RUSTFLAGS=$flags"
(cd "$repo/crates/fundacad-app" &&
  CARGO_TARGET_DIR=$work/target-app cargo build --locked --release --target "$triple" --features one-process)
rm -rf "$work/kernel/$triple/OCCT/build"

stage=$work/stage-$kind
app=$stage/Payload/FundaCAD.app
rm -rf "$stage"
mkdir -p "$app"
cp "$work/target-app/$triple/release/fundacad-app" "$repo/LICENSE" "$app/"
icons=()
for size in 120 152 167 180; do
  rsvg-convert -w $size -h $size -a -b '#16181D' "$repo/crates/fundacad-app/assets/brand/fundacad-mark.svg" \
    -o "$app/Icon$size.png"
  icons+=("Icon$size.png")
done
python3 "$here/info-plist.py" "$repo/packaging/fc2/macos/Info.plist" "$FUNDACAD_VERSION" "$sdk" "${icons[@]}" \
  > "$app/Info.plist"
plutil -lint "$app/Info.plist"
plutil -convert binary1 "$app/Info.plist"

if [ "$kind" = device ]; then
  ipa=$out/FundaCAD-$FUNDACAD_VERSION-ios-unsigned.ipa
  rm -f "$ipa"
  (cd "$stage" && zip -qr -X "$ipa" Payload)
  unzip -l "$ipa"
else
  # The simulator does not start a folder without a seal, one that names nobody is enough.
  codesign --force --sign - "$app"
  rm -rf "$out/FundaCAD.app"
  cp -R "$app" "$out/"
  (cd "$out" && rm -f FundaCAD.app.zip && zip -qr -X FundaCAD.app.zip FundaCAD.app)
fi
