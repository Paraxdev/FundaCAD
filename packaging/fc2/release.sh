#!/usr/bin/env bash
# Checks and publishes a FundaCAD 2 release candidate or finished release for fc2-app.yml, see docs/PACKAGING.md.
# Usage: release.sh check           refuses a release that may not go out, else prints tag=<its tag>
#        release.sh publish <dist>  <dist> holds every download with its .sig beside it, and the plugin list
# Env: R (owner/name), KIND (rc or stable), VERSION, REF, SHA, GH_TOKEN. For check also SIGNING, the variable
# UPDATER_SIGNING. For publish also SIGN_RESULT and DRY_RUN, only "false" uploads.
set -euo pipefail
shopt -s extglob nullglob

here=$(cd "$(dirname "$0")" && pwd)
RC_TAG=v2-rc
py=${PYTHON:-python3}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

die() { echo "::error::$*" >&2; exit 1; }
feed_py() { "$py" "$here/update-feed.py" "$@"; }

# Sets TAG, LATEST, own (none, draft or published), rc_release, rc_feed (the version people on v2-rc are offered) and
# before, the tags $VERSION comes after that are out with a feed.
preflight() {
  [ "$REF" = refs/heads/main ] || die "a release is built from main only, not from $REF"
  local n='(0|[1-9][0-9]*)'
  local core="([2-9]|[1-9][0-9]+)\\.$n\\.$n"
  case "$KIND" in
    rc) [[ $VERSION =~ ^$core-rc\.[1-9][0-9]*$ ]] || die "$VERSION is not a release candidate version such as 2.0.0-rc.1" ;;
    stable) [[ $VERSION =~ ^$core$ ]] || die "$VERSION is not a finished version such as 2.0.0" ;;
    *) die "the kind is $KIND, not rc or stable" ;;
  esac
  TAG=v$VERSION
  LATEST=$([ "$KIND" = stable ] && echo true || echo false)
  feed_py --check-release "$TAG" "$VERSION" "$LATEST"
  feed_py --check-release "$RC_TAG" "$VERSION" false

  gh api --paginate "repos/$R/releases?per_page=100" \
    --jq '.[] | [.tag_name, .draft, ([.assets[].name] | index("latest.json") != null)] | @tsv' > "$tmp/releases.tsv" \
    || die "the list of releases could not be read"
  own=none rc_release=no rc_feed= before=()
  local tag draft has_feed
  while IFS=$'\t' read -r tag draft has_feed; do
    has_feed=${has_feed%$'\r'}
    if [ "$tag" = "$TAG" ]; then
      [ "$own" = published ] || own=$([ "$draft" = true ] && echo draft || echo published)
      continue
    fi
    [ "$draft" != true ] || continue
    if [ "$tag" = "$RC_TAG" ]; then
      rc_release=yes
      if [ "$has_feed" = true ]; then
        mkdir -p "$tmp/rc"
        gh release download "$RC_TAG" --repo "$R" --pattern latest.json --dir "$tmp/rc" --clobber
        rc_feed=$(feed_py --feed-version "$tmp/rc/latest.json" | tr -d '\r')
      fi
    # A finished 2.0.1 may follow 2.1.0-rc.1, a candidate has to be newer than everything.
    elif [[ $tag =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || { [ "$KIND" = rc ] && [[ $tag =~ ^v[0-9.]+-rc\.[0-9]+$ ]]; }; then
      feed_py --after "$VERSION" "$tag" || die "$tag is already out, $VERSION has to be newer"
      # FundaCAD 1's releases never had an Android app.
      [ "$has_feed" != true ] || [[ $tag == v[01].* ]] || before+=("$tag")
    fi
  done < "$tmp/releases.tsv"
  if [ "$KIND" = rc ] && [ -n "$rc_feed" ] && [ "$rc_feed" != "$VERSION" ]; then
    feed_py --after "$VERSION" "$rc_feed" || die "the $RC_TAG feed already has $rc_feed, $VERSION has to be newer"
  fi

  if [ "$own" != published ]; then
    gh api "repos/$R/git/matching-refs/tags/$TAG" --jq '.[] | [.ref, .object.sha] | @tsv' > "$tmp/refs.tsv" \
      || die "the tags could not be read"
    local ref sha
    while IFS=$'\t' read -r ref sha; do
      [ "$ref" != "refs/tags/$TAG" ] || [ "${sha%$'\r'}" = "$SHA" ] \
        || die "the tag $TAG already exists on another commit, ${sha%$'\r'}"
    done < "$tmp/refs.tsv"
  fi
}

notes() {
  if [ "$KIND" = rc ]; then
    printf 'FundaCAD %s, a version to test before FundaCAD %s is finished, built at [`%s`](https://github.com/%s/commit/%s). Keep a copy of parts you save in it.\n\n' \
      "$VERSION" "${VERSION%%-*}" "${SHA:0:9}" "$R" "$SHA"
  else
    printf 'FundaCAD %s, built at [`%s`](https://github.com/%s/commit/%s).\n\n' "$VERSION" "${SHA:0:9}" "$R" "$SHA"
  fi
  bash "$here/changelog.sh" "$SHA" "$KIND" || echo "::warning::no changelog for these notes" >&2
  printf 'The [install page](https://fundacad.dev/start/install/) says which file to take for Windows, macOS and Linux.\n\n'
  if [ -f fundacad-2-experimental-android-arm64.apk ]; then
    printf -- '- `fundacad-2-experimental-android-arm64.apk` is for Android 10 and later on 64 bit ARM. It updates itself. An installed one that says under Preferences > Updates that it does not has to be replaced by hand once.\n'
  fi
  printf -- '- The setup, portable, AppImage, macOS and Android builds update themselves, Preferences > Updates. `latest.json` and the `.sig` files are for that.\n'
  printf -- '- Each `.fplugin` file is one plugin for every system. Open it in FundaCAD 2, and it asks before it installs.\n'
  printf -- '- FundaCAD 2 installs beside FundaCAD 1 and does not update or remove it. Settings, shortcuts, themes and plugins are not taken over.\n'
  printf -- '- A part saved in FundaCAD 2 can come out different in FundaCAD 1. Keep a copy of every part you use in both versions.\n\n'
  printf 'Check a download against `SHA256SUMS.txt`.\n'
}

# Fills $tmp/out with the plugin list and feed that go on v2-rc.
publish_version() {
  mkdir "$tmp/out"
  if [ "$own" = published ]; then
    # An earlier try of this run got this far, what is left is v2-rc.
    gh release download "$TAG" --repo "$R" --dir "$tmp/out" \
      --pattern SHA256SUMS.txt --pattern latest.json --pattern fundacad-2-plugins.json
    diff -q --strip-trailing-cr SHA256SUMS.txt "$tmp/out/SHA256SUMS.txt" > /dev/null \
      || die "$TAG is already out with other files, take the next version"
    echo "$TAG is already out with these files"
    return
  fi
  cp latest.json fundacad-2-plugins.json "$tmp/out/"
  local title="FundaCAD ${VERSION/-rc./ Release Candidate }" old
  if [ "$own" = draft ]; then
    gh release edit "$TAG" --repo "$R" --target "$SHA" --title "$title" --notes-file "$tmp/notes.md"
    gh release view "$TAG" --repo "$R" --json assets --jq '.assets[].name' > "$tmp/old.txt"
    while IFS= read -r old; do
      gh release delete-asset "$TAG" "${old%$'\r'}" --repo "$R" --yes < /dev/null
    done < "$tmp/old.txt"
  else
    gh release create "$TAG" --repo "$R" --draft --target "$SHA" --title "$title" --notes-file "$tmp/notes.md"
  fi
  # Nobody sees a draft, so the version, its feed and the Latest mark appear in one step.
  gh release upload "$TAG" --repo "$R" "${files[@]}" SHA256SUMS.txt "${sigs[@]}"
  gh release upload "$TAG" --repo "$R" latest.json
  local pre=true
  [ "$KIND" = rc ] || pre=false
  gh release edit "$TAG" --repo "$R" --draft=false --prerelease="$pre" --latest="$LATEST"
}

refresh_rc() {
  if [ -n "$rc_feed" ] && feed_py --after "$rc_feed" "$VERSION"; then
    echo "::notice::people on Release Candidate already have $rc_feed, so $RC_TAG stays as it is"
    return
  fi
  local title='Updater files for Release Candidate (not for download)'
  printf 'FundaCAD on the Release Candidate channel reads its updates and its plugin list here. The downloads are on [%s](https://github.com/%s/releases/tag/%s).\n' \
    "$TAG" "$R" "$TAG" > "$tmp/rc.md"
  if [ "$rc_release" = yes ]; then
    gh release edit "$RC_TAG" --repo "$R" --prerelease --latest=false --title "$title" --notes-file "$tmp/rc.md"
  else
    gh release create "$RC_TAG" --repo "$R" --target "$SHA" --prerelease --latest=false --title "$title" --notes-file "$tmp/rc.md"
  fi
  gh release upload "$RC_TAG" --repo "$R" --clobber "$tmp/out/fundacad-2-plugins.json"
  gh release upload "$RC_TAG" --repo "$R" --clobber "$tmp/out/latest.json"
}

# Dies when the APK's version code is not above the one in the feed $2, which people on $1 may have installed.
android_rises() {
  feed_py --android-after latest.json "$2" \
    || die "the version code of the Android app is not above the one $1 has, Android would refuse it. Start a new run"
}

publish() {
  cd "$1"
  preflight
  [ "$SIGN_RESULT" = success ] || die "the downloads are not signed ($SIGN_RESULT), nobody could update to this release"
  files=(fundacad-2-experimental-!(*.sig) FundaCAD-2-experimental-!(*.sig) *.fplugin fundacad-2-plugins.json)
  sigs=()
  local f
  for f in "${files[@]}"; do
    [ -s "$f" ] || die "$f is missing or empty"
    [ -s "$f.sig" ] || die "$f has no signature"
    sigs+=("$f.sig")
  done
  grep -q "/releases/download/$TAG/" fundacad-2-plugins.json || die "the plugin list does not point at $TAG"
  sha256sum "${files[@]}" > SHA256SUMS.txt
  feed_py . "$VERSION" "https://github.com/$R/releases/download/$TAG" latest.json
  if [ -n "$rc_feed" ] && feed_py --after "$VERSION" "$rc_feed"; then
    android_rises "$RC_TAG" "$tmp/rc/latest.json"
  fi
  if [ -f fundacad-2-experimental-android-arm64.apk ] && [ "$own" != published ]; then
    local tag
    mkdir -p "$tmp/before"
    for tag in "${before[@]}"; do
      gh release download "$tag" --repo "$R" --pattern latest.json --dir "$tmp/before" --clobber
      android_rises "$tag" "$tmp/before/latest.json"
    done
  fi
  notes > "$tmp/notes.md"
  if [ "$DRY_RUN" != false ]; then
    echo "Dry run, nothing was uploaded. $TAG would go out with Latest $LATEST and ${#files[@]} files:"
    printf '  %s\n' "${files[@]}"
    cat "$tmp/notes.md"
    return
  fi
  publish_version
  refresh_rc
}

case "${1:-}" in
  check)
    [ "$SIGNING" = true ] || die "update signing is off (UPDATER_SIGNING), nobody could update to this release"
    preflight
    [ "$own" != published ] || die "$TAG is already out"
    echo "tag=$TAG"
    ;;
  publish) publish "${2:?the folder with the downloads}" ;;
  *) echo "usage: $0 check | publish <dist>" >&2; exit 2 ;;
esac
