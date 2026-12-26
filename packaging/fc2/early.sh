#!/usr/bin/env bash
# Puts each download of a dev run on the v2-early pre-release as its job finishes, before the tests pass.
# v2-experimental, which installs update from, is not touched. Needs GH_TOKEN, R, RUN_ID, SHA and VERSION.
set -euo pipefail
TAG=v2-early
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# Runs before the first upload and not before, so the last run's files stay until this run has one of its own.
start() {
  {
    printf '> [!CAUTION]\n'
    printf '> **Untested.** Each file goes up as soon as it is built, before the tests pass. For a tested build take [v2-experimental](https://github.com/%s/releases/tag/v2-experimental).\n\n' "$R"
    printf 'FundaCAD %s, built from [`%s`](https://github.com/%s/commit/%s). Install it by hand, installed copies are not offered these files as an update.\n' "$VERSION" "${SHA:0:9}" "$R" "$SHA"
  } > "$work/notes.md"

  # GitHub refuses this token a tag move across a commit that changes a workflow file, the old tag then stays.
  gh api -X PATCH "repos/$R/git/refs/tags/$TAG" -f sha="$SHA" -F force=true > /dev/null 2>&1 ||
    gh api -X POST "repos/$R/git/refs" -f ref="refs/tags/$TAG" -f sha="$SHA" > /dev/null 2>&1 ||
    echo "::warning::the $TAG tag could not be moved to $SHA"

  local flags=(--repo "$R" --prerelease --latest=false --title 'FundaCAD 2 early build (untested)' --notes-file "$work/notes.md")
  local old a
  if gh release view "$TAG" --repo "$R" > /dev/null 2>&1; then
    old=$(gh release view "$TAG" --repo "$R" --json assets --jq '.assets[].name') || return 1
    for a in $old; do gh release delete-asset "$TAG" "$a" --repo "$R" --yes || return 1; done
    gh release edit "$TAG" "${flags[@]}"
  else
    gh release create "$TAG" "${flags[@]}"
  fi
}

started=
declare -A posted
post() {
  rm -rf "$work/a" "$work/a.zip"
  gh api "repos/$R/actions/artifacts/$1/zip" > "$work/a.zip" &&
    unzip -q "$work/a.zip" -d "$work/a" || return 1
  if [ -z "$started" ]; then
    start || return 1
    started=1
  fi
  gh release upload "$TAG" --repo "$R" --clobber "$work"/a/*
}

tries=0
while :; do
  # A re-run of an older push must not put its files back, and a running one hands over to the newer push.
  if newest=$(gh api "repos/$R/actions/workflows/fc2-app.yml/runs?branch=dev&event=push&per_page=1" \
    --jq '.workflow_runs[0].id') && [ "$newest" -gt "$RUN_ID" ]; then
    echo "::notice::a newer push to dev has the $TAG release now"
    exit 0
  fi
  # fc2-sign is listed once every build job has ended, so a pass that sees it has every file there will be.
  built=$(gh api "repos/$R/actions/runs/$RUN_ID/jobs?per_page=100" --jq '[.jobs[] | select(.name == "fc2-sign")] | length') ||
    built=0
  listed=yes
  list=$(gh api "repos/$R/actions/runs/$RUN_ID/artifacts?per_page=100" \
    --jq '.artifacts[] | select(.name | test("^(fundacad|FundaCAD)-2-experimental-")) | "\(.id) \(.name)"') ||
    { listed=no list=; }
  missed=0
  while read -r id name; do
    if [ -z "$id" ] || [ -n "${posted[$id]:-}" ]; then continue; fi
    if post "$id" < /dev/null; then
      posted[$id]=1
      echo "posted $name"
    else
      missed=$((missed + 1))
      echo "::warning::could not post $name"
    fi
  done <<< "$list"
  if [ "$built" = 1 ]; then
    [ "$listed" = yes ] && [ "$missed" = 0 ] && break
    tries=$((tries + 1))
    if [ "$tries" = 5 ]; then
      echo "::error::some downloads of this run are not on $TAG"
      exit 1
    fi
  fi
  sleep "${INTERVAL:-45}"
done
