#!/usr/bin/env bash
# Starts the simulator's FundaCAD.app and keeps a picture of its start screen and of each document.
# Usage: start-app.sh <FundaCAD.app> <picture folder> <document>...
# Needs a booted simulator. Fails when the app does not start, or is not running any more when its picture is taken.
set -euo pipefail

[ $# -ge 2 ] || { sed -n '2,/^set/{/^set/!s/^# \{0,1\}//p;}' "$0" >&2; exit 2; }
app=$1
mkdir -p "$2"
# The system opens the files for the app's output itself, a path of this folder is none there.
out=$(cd "$2" && pwd); shift 2
id=dev.fundacad.Experimental
xcrun simctl install booted "$app"
data=$(xcrun simctl get_app_container booted "$id" data)

picture() {
  local name=$1 said pid; shift
  xcrun simctl terminate booted "$id" 2>/dev/null || true
  if said=$(xcrun simctl launch --stdout="$out/$name.out.txt" --stderr="$out/$name.err.txt" booted "$id" "$@"); then
    pid=${said##* }
    sleep "${WAIT:-45}"
  else
    pid=
  fi
  xcrun simctl io booted screenshot "$out/$name.png"
  cp "$data/Documents/Logs/fundacad.log" "$out/$name.log" || true
  if [ -z "$pid" ] || ! ps -p "$pid" >/dev/null; then
    echo "$name: the app ended or never started"
    tail -40 "$out/$name.err.txt" "$out/$name.log" || true
    xcrun simctl spawn booted log show --last 3m --style compact \
      --predicate 'eventMessage CONTAINS[c] "fundacad" OR process == "fundacad-app"' > "$out/$name.system.txt" || true
    grep -iE 'error|denied|fail|crash|exit|signal' "$out/$name.system.txt" | head -60 || true
    find ~/Library/Logs/DiagnosticReports -name 'fundacad-app*' -exec cp {} "$out/" \; || true
    return 1
  fi
}

failed=0
picture start || failed=1
if [ "${SIMCTL_CHILD_LANGUAGE:-}" = de ]; then
  # German is a choice in Preferences. System only selects languages with full coverage.
  config=$(mktemp -d "$data/tmp/fundacad-de.XXXXXX")
  echo '{"language":"de"}' > "$config/settings.json"
  SIMCTL_CHILD_FUNDA_CONFIG_DIR="$config" picture start-de || failed=1
fi
for doc in "$@"; do
  name=$(basename "$doc" .funda)
  cp "$doc" "$data/Documents/"
  picture "$name" "$data/Documents/$(basename "$doc")" || failed=1
done
exit $failed
