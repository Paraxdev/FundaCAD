#!/usr/bin/env bash
# Plays a list of touches in the simulator's FundaCAD and keeps its pictures. start-app.sh installs the app.
# Usage: touch.sh <device id> <steps file> <picture folder>
# Needs the booted simulator and xcodegen. Fails when the app ends.
set -euo pipefail

[ $# -eq 3 ] || { sed -n '2,/^set/{/^set/!s/^# \{0,1\}//p;}' "$0" >&2; exit 2; }
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$3"
steps=$(cd "$(dirname "$2")" && pwd)/$(basename "$2") shots=$(cd "$3" && pwd)
name=$(basename "$2" .txt)
build=$(mktemp -d)
cp "$here"/touch/{project.yml,Touch.swift} "$build/"
cd "$build"
xcodegen generate --quiet
xcrun simctl terminate "$1" dev.fundacad.Experimental 2>/dev/null || true
xcrun simctl launch "$1" dev.fundacad.Experimental
keep_log() { cp "$(xcrun simctl get_app_container "$1" dev.fundacad.Experimental data)/Documents/Logs/fundacad.log" "$shots/$name.app.txt"; }
TEST_RUNNER_STEPS=$steps TEST_RUNNER_SHOTS=$shots xcodebuild test -project Touch.xcodeproj -scheme Touch \
  -destination "id=$1" -derivedDataPath "$build/out" > "$shots/$name.touch.log" 2>&1 || {
  keep_log "$1" || true
  grep -E "error|^step|failed" "$shots/$name.touch.log" | tail -40
  xcrun simctl spawn "$1" log show --last 5m --style compact --predicate 'process == "fundacad-app"' \
    > "$shots/$name.touch.system.txt" || true
  find ~/Library/Logs/DiagnosticReports -name 'fundacad-app*' -exec cp {} "$shots/" \; || true
  exit 1
}
keep_log "$1"
