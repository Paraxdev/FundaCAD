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
  bash "$here/touch.sh" "$device" "$here/touch/$name.txt" "$shots/$name" || failed=1
  if [ "$name" = iphone ]; then
    bash "$here/touch.sh" "$device" "$here/touch/iphone-save.txt" "$shots/$name" || failed=1
    local data
    data=$(xcrun simctl get_app_container "$device" dev.fundacad.Experimental data)
    python3 -c '
import json, sys
with open(sys.argv[1]) as f:
    features = json.load(f)["features"]
assert any(feature["type"] == "fillet" for feature in features), "the saved bracket has no fillet"
' "$data/Documents/Untitled.funda" || failed=1
    bash "$here/touch.sh" "$device" "$here/touch/iphone-open.txt" "$shots/$name" || failed=1
    # Each launch appends to the same log. Only the last one opened the picked file.
    if ! awk '/\[INFO\] FundaCAD .* log in / { built=0 }
              /mesh rebuild .*, 1 bodies .* [1-9][0-9]* tris/ { built=1 }
              END { exit !built }' "$shots/$name/iphone-open.app.txt"; then
      echo "The picked bracket did not rebuild."
      failed=1
    fi
  fi
  xcrun simctl shutdown "$device"
}

play iphone "iPhone Pro"
# The other half of the app's looks, so one run sees both.
export SIMCTL_CHILD_FUNDA_THEME=fundacad SIMCTL_CHILD_LANGUAGE=de
play ipad "iPad Pro 11"
exit $failed
