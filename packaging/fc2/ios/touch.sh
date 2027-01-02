#!/usr/bin/env bash
# Plays a list of touches in the simulator's FundaCAD and keeps its pictures. start-app.sh installs the app.
# Usage: touch.sh <device id> <steps file> <picture folder>
# Needs the booted simulator and xcodegen. Fails when the app ends.
set -euo pipefail

[ $# -eq 3 ] || { sed -n '2,/^set/{/^set/!s/^# \{0,1\}//p;}' "$0" >&2; exit 2; }
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$3"
steps=$(cd "$(dirname "$2")" && pwd)/$(basename "$2") shots=$(cd "$3" && pwd)
build=$(mktemp -d)
cp "$here"/touch/{project.yml,Touch.swift} "$build/"
cd "$build"
xcodegen generate --quiet
TEST_RUNNER_STEPS=$steps TEST_RUNNER_SHOTS=$shots xcodebuild test -project Touch.xcodeproj -scheme Touch \
  -destination "id=$1" -derivedDataPath "$build/out" > "$shots/touch.log" 2>&1 || {
  grep -E "error|^step|failed" "$shots/touch.log" | tail -40
  exit 1
}
