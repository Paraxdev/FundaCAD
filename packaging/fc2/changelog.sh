#!/usr/bin/env bash
# Release notes from the changelog commits, empty commits named `changelog(new|faster|fix): what the user notices`.
# Usage: changelog.sh <commit> [stable]
# Takes those since the newest release or candidate, with stable since the newest finished release.
set -euo pipefail
cd "${CHANGELOG_REPO:-$(dirname "$0")}"
head=$(git rev-parse --verify "$1^{commit}")
release='^v([2-9]|[1-9][0-9]+)\.[0-9]+\.[0-9]+'
[ "${2:-}" = stable ] || release+='(-rc\.[0-9]+)?'
since=
for tag in $(git -c versionsort.suffix=-rc tag -l 'v*' --sort=-v:refname); do
  # A second try of a release finds its own tag on this commit.
  if [[ $tag =~ $release$ ]] && [ "$(git rev-parse "$tag^{commit}")" != "$head" ]; then
    since=$tag
    break
  fi
done
log=$(git log --reverse --format=%s "${since:+$since..}$head")
grep -qE '^changelog\((new|faster|fix)\): ' <<< "$log" || exit 0

section() {
  local lines
  lines=$(sed -n "s/^changelog($1): /- /p" <<< "$log")
  [ -z "$lines" ] || printf '### %s\n\n%s\n\n' "$2" "$lines"
}
printf '## Changes%s\n\n' "${since:+ since ${since#v}}"
section new New
section faster Faster
section fix Fixed
