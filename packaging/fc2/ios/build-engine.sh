#!/usr/bin/env bash
# Builds fundacad-engine for iOS 15 and later from this checkout, on an Apple silicon Mac with Xcode.
# Usage: build-engine.sh <work-dir> [device|simulator]...
# Both when none is named. An app on a device may not start it, so the app links the same crates instead. This program
# proves that the kernel works there, see check-engine.sh. Needs rustup, cmake and about 10 GB in <work-dir>.
set -euo pipefail

[ $# -ge 1 ] || { sed -n '2,/^set/{/^set/!s/^# \{0,1\}//p;}' "$0" >&2; exit 2; }
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$1"
work=$(cd "$1" && pwd); shift
[ $# -gt 0 ] || set -- device simulator
cd "$here/../../.."
for kind in "$@"; do
  . "$here/env.sh" "$kind"
  CARGO_TARGET_DIR=$work/target-engine cargo build --locked --release --target "$triple" -p fundacad-cli
  # The kernel is installed by now, its build tree is large.
  rm -rf "$work/kernel/$triple/OCCT/build"
  ls -l "$work/target-engine/$triple/release/fundacad-engine"
done
