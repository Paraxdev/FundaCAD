#!/usr/bin/env bash
# Starts the simulator's FundaCAD.app on an iPhone and on an iPad, plays the touches of both and keeps the pictures.
# Usage: simulator.sh <FundaCAD.app> <picture folder>
# Needs Xcode and xcodegen. Fails when the app does not start or ends on the way.
set -euo pipefail

[ $# -eq 2 ] || { sed -n '2,/^set/{/^set/!s/^# \{0,1\}//p;}' "$0" >&2; exit 2; }
here=$(cd "$(dirname "$0")" && pwd)
app=$1 shots=$2
failed=0

play() {
  local name=$1 device
  device=$(xcrun simctl list devices available -j | python3 -c '
import json, sys
words = sys.argv[1].split()
systems = sorted(json.load(sys.stdin)["devices"].items())
print([d["udid"] for _, some in systems for d in some if all(w in d["name"] for w in words)][-1])' "$2")
  echo "$name: $(xcrun simctl list devices | grep "$device")"
  xcrun simctl bootstatus "$device" -b > /dev/null
  bash "$here/start-app.sh" "$app" "$shots/$name" "$here/../../../examples/templates/wall-bracket.funda" || failed=1
  # Saving adds a second recent document and moves the examples down.
  for steps in "$here/touch/$name.txt" "$here/touch/$name-"*.txt; do
    [ -f "$steps" ] || continue
    bash "$here/touch.sh" "$device" "$steps" "$shots/$name" || failed=1
  done
  xcrun simctl shutdown "$device"
}

play iphone "iPhone Pro"
# The other half of the app's looks, so one run sees both.
export SIMCTL_CHILD_FUNDA_THEME=fundacad SIMCTL_CHILD_LANGUAGE=de
play ipad "iPad Pro 11"
exit $failed
