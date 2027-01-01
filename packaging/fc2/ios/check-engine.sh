#!/usr/bin/env bash
# Builds the same parts with the simulator's engine and with one for this Mac and compares them.
# Usage: check-engine.sh <work-dir> <reference engine>
# Needs a booted simulator and build-engine.sh <work-dir> simulator run before.
set -euo pipefail

[ $# -eq 2 ] || { sed -n '2,/^set/{/^set/!s/^# \{0,1\}//p;}' "$0" >&2; exit 2; }
repo=$(cd "$(dirname "$0")/../../.." && pwd)
work=$(cd "$1" && pwd)
# check-engine.py starts an engine with an environment of its own, and simctl hands on only what has its prefix.
cat > "$work/simulator-engine" <<E
#!/bin/bash
for name in TMPDIR FUNDACAD_DISK_CACHE FUNDACAD_SHIPPED_PLUGIN_DIR; do
  export "SIMCTL_CHILD_\$name=\${!name}"
done
export HOME="$HOME"
unset TMPDIR
exec xcrun simctl spawn booted "$work/target-engine/aarch64-apple-ios-sim/release/fundacad-engine" "\$@"
E
chmod +x "$work/simulator-engine"
python3 "$repo/packaging/fc2/android/check-engine.py" "$repo" "$2" "$work/simulator-engine"
