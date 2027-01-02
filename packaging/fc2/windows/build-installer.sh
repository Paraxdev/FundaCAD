#!/usr/bin/env bash
# Packs the portable folder into FundaCAD 2's per user setup.exe, on Windows under Git Bash.
# Usage: build-installer.sh <folder with the three programs, fundacad-thumbs.dll, LICENSE and README.txt> <out.exe> [version]
# The NSIS in nsis.sha256 is fetched into $TOOLS (default a temp dir).
set -euo pipefail

[ $# -ge 2 ] || { echo "usage: $0 <folder> <out.exe> [version]" >&2; exit 2; }
here=$(cd "$(dirname "$0")" && pwd)
src=$(cygpath -w "$(realpath "$1")")
out=$(cygpath -w "$(realpath -m "$2")")
version=${3:-2}
tools=${TOOLS:-$(mktemp -d)}

pins="$here/nsis.sha256"
mkdir -p "$tools"
while read -r sha file url; do
  [ -f "$tools/$file" ] || curl -fsSL --retry 5 --retry-all-errors --retry-delay 10 -o "$tools/$file" "$url"
done < <(grep -v -e '^#' -e '^[[:space:]]*$' "$pins")
(cd "$tools" && grep -v -e '^#' -e '^[[:space:]]*$' "$pins" | awk '{ print $1 "  " $2 }' | sha256sum -c --strict --quiet -)
rm -rf "$tools/nsis"
mkdir "$tools/nsis"
# Git Bash on the CI images has no unzip and its own tar reads no zip, the one in System32 does.
"$(cygpath -S)/tar.exe" -xf "$(cygpath -w "$tools/nsis-3.11.zip")" -C "$(cygpath -w "$tools/nsis")"

"$tools/nsis/nsis-3.11/makensis.exe" -V2 -NOCD "-DSRC=$src" "-DOUT=$out" "-DVERSION=$version" \
  "$(cygpath -w "$here/installer.nsi")"
