#!/bin/sh
# Repo hygiene: fail if files that belong to a developer's machine or to an AI
# agent's session have been committed. This is a PUBLIC repo, so "it's only
# clutter" still means publishing a username, a home-directory layout, or tooling
# config that has nothing to do with FundaCAD.
#
# .gitignore alone is not enough: it only stops NEW untracked matches, and says
# nothing about a path that is already tracked (which is how .claude/settings.json
# got in) or one added with `git add -f`. This checks what git ACTUALLY tracks.
#
# Runs in CI and locally:  sh scripts/check-repo-hygiene.sh
set -eu

fail=0
note() { printf '  %s\n' "$1"; fail=1; }

# --- paths that must never be tracked ---------------------------------------
# Agent/session artifacts and editor state. Add to this list rather than relying
# on people noticing in review.
forbidden='
.claude/
.fable/
.cursor/
.emergent/
.aider*
handoff.md
CLAUDE.md
AGENTS.md
memory/
.vscode/
.idea/
.DS_Store
evals/
norn/
test_reports/
'

echo "checking tracked paths…"
for pat in $forbidden; do
  hits=$(git ls-files -- "$pat" "**/$pat" 2>/dev/null || true)
  if [ -n "$hits" ]; then
    note "tracked but should not be ($pat):"
    printf '%s\n' "$hits" | sed 's/^/    /'
  fi
done

# --- CAD models: the developer's own parts must never be published ------------
# A document/.3mf/.stl/.step is a real part — geometry, dimensions, sometimes a
# customer's job. .gitignore covers new files in the paths it names, but says
# nothing about `git add -f` or a model that predates the rule, which is exactly
# why this checks what git ACTUALLY tracks.
#
# Allowed: tests/fixtures/closed_room.funda, three primitives for the flash test,
# tests/fixtures/fc1_bspline.funda, three hand written splines for the round trip test,
# the synthetic bench fixture the perf harness needs, the generated
# assembly-tree fixtures (boxes emitted by tools/gen_asm_fixtures.py — no real
# geometry, reproducible from source), the loose face fixtures written by
# crates/fundacad-geom/tests/step/gen_loose_faces.py (and sbsm_bad_vertex_ref.step, a copy of one edited by hand to mistype a vertex ref), the inside out boxes
# written by crates/fundacad-geom/tests/step/gen_inside_out.py, the block with an
# edge off its faces written by crates/fundacad-geom/tests/step/gen_heal_edge_off.py,
# the compressed STEP copies and XBF documents written by
# crates/fundacad-geom/tests/step/gen_compressed.py, the Rhino files written by
# crates/fundacad-geom/tests/rhino/gen_3dm.py, the DXF drawings written by
# crates/fundacad-geom/tests/dxf/gen_dxf.py, the FBX scenes written by
# crates/fundacad-geom/tests/fbx/gen_fbx.py and gen_fbx_blender.py, the 3DS scenes written by
# crates/fundacad-geom/tests/threeds/gen_3ds.py, the SVG drawings written by
# crates/fundacad-geom/tests/svg/gen_svg.py (and the app's own icons and brand art), the IFC fixtures written by hand
# or taken from ifc-lite's public test models,
# and third_party sample
# models that ship with vendored code. The stress samples in examples/stress
# are allowed too: small parts modelled from parameters so the Stress panel has
# something to open, and Home's templates in examples/templates, the same two
# parts plus a parametric plate, box and capsule holder. So is the generic printer STEP file
# (tests/fixtures/printer_3000.stpz) written by
# scripts/examples/gen_printer.py, and the hand written files in tests/fixtures/versions
# (one per document version, plus segmented.fundab for the segmented geometry format), tests/fixtures/future and the
# synthetic ZIP containers in tests/fixtures/containers, as an older zip crate wrote them. Add to this list only for files that are genuinely
# synthetic or already public.
echo "checking for tracked CAD models…"
models=$(git ls-files -- '*.funda' '*.fundab' '*.neocad' '*.sindri' '*.3mf' '*.stl' '*.step' '*.stp' '*.igs' '*.iges' '*.FCStd' '*.fcstd' '*.stpz' '*.gz' '*.xbf' '*.3dm' '*.ifc' '*.dxf' '*.fbx' '*.3ds' '*.svg' 2>/dev/null \
  | grep -vE '^(tests/fixtures/textured_box\.funda$|tests/fixtures/closed_room\.funda$|tests/fixtures/fc1_bspline\.funda$|tests/fixtures/asm_[a-z_]+\.step$|tests/fixtures/loose_faces_[a-z_]+\.step$|tests/fixtures/inside_out_[a-z_]+\.step$|tests/fixtures/heal_edge_off\.step$|tests/fixtures/sbsm_bad_vertex_ref\.step$|tests/fixtures/(two_parts_mode[01]|face_soup)\.igs$|tests/fixtures/(plate|bracket)\.FCStd$|tests/fixtures/asm_colors(\.stpz|_zip\.stpz|\.step\.gz)$|tests/fixtures/(two_parts(_m)?|shared_inch)\.xbf$|tests/fixtures/rhino_[a-z_]+\.3dm$|tests/fixtures/ifc_[a-z_]+\.ifc$|tests/fixtures/dxf_[a-z_0-9]+\.dxf$|tests/fixtures/fbx_[a-z_0-9]+\.fbx$|tests/fixtures/threeds_[a-z_0-9]+\.3ds$|tests/fixtures/svg_[a-z_0-9]+\.svg$|src/assets/|assets/brand/|crates/fundacad-app/assets/|examples/stress/[a-z0-9-]+\.funda$|examples/templates/[a-z0-9-]+\.funda$|tests/fixtures/printer_[0-9]+\.stpz$|tests/fixtures/versions/(v[0-9]+|segmented)\.fundab?$|tests/fixtures/future/[a-z0-9_]+\.funda$|tests/fixtures/containers/[a-z0-9_]+\.funda$|third_party/)' || true)
if [ -n "$models" ]; then
  note "tracked CAD model — is this a real part in a public repo?:"
  printf '%s\n' "$models" | sed 's/^/    /'
fi

# --- developer-machine paths inside tracked files ----------------------------
# A hardcoded /home/<user>/... is either a privacy leak or a script that only
# works on one machine — packaging/setup-spacemouse.sh was both.
#
# Allowed: synthetic users in test fixtures (the path-redaction tests need a
# realistic-looking path to redact). Anything else must be made relative.
echo "checking for hardcoded home directories…"
homes=$(git grep -InE '/(home|Users)/[a-z][a-z0-9_-]+/' -- . \
  ':(exclude)third_party/**' ':(exclude)package-lock.json' 2>/dev/null \
  | grep -vE '/(home|Users)/(alice|bob|user|username|youruser|me|test)/' || true)
if [ -n "$homes" ]; then
  note "hardcoded developer home directory:"
  printf '%s\n' "$homes" | cut -c1-160 | sed 's/^/    /'
fi

# --- former product names -----------------------------------------------------
# Product NAMES only, not the lowercase identifiers. Several of those are kept on
# purpose and are not drift: the `.sindri` and `.neocad` extensions are still
# opened (src/io/documentExt.ts), the pre-rename localStorage keys are still read
# (src/ui/storedSetting.ts), the retired `SINDRI_*` / `SINDRICAD_*` environment
# variables still answer alongside the `FUNDACAD_*` ones (crates/fundacad-engine
# src/ws.rs, crates/fundacad-mcp/src/link.rs, src-tauri/src/webkit.rs). Those are compatibility
# with things outside this repository — a user's shell profile, their saved
# settings, their cache — not leftovers.
#
# `Neocad` joins the list with the second rename. It is a real brand held by
# someone else, which is why the app is not called it any more, so a stray one
# in a shipped string or a doc is the thing this check exists to catch.
#
# This script is excluded from its own scan: it necessarily contains the strings
# it looks for. CHANGELOG.md is excluded because it is inherited release history,
# and those entries describe builds that really were called that. README.md is
# excluded because it names the upstream project as attribution.
echo "checking for former product names…"
old=$(git grep -In -e 'Verxa' -e 'SindriCAD' -e 'Neocad' -- . \
  ':(exclude)third_party/**' ':(exclude)scripts/check-repo-hygiene.sh' \
  ':(exclude)CHANGELOG.md' ':(exclude)README.md' 2>/dev/null || true)
if [ -n "$old" ]; then
  note "a former product name is still present:"
  printf '%s\n' "$old" | sed 's/^/    /'
fi

# --- em dashes ----------------------------------------------------------------
# House style: a comma, never a dash, for a break inside a sentence. "the file is
# large, so it is streamed", not "the file is large — so it is streamed".
#
# This is enforceable where the spaced hyphen is not, because an em dash is never
# syntax in any language here: every one of the 4,391 removed lived in a comment,
# a docstring, a Markdown paragraph or a string literal. A spaced hyphen is
# `Date.now() - t0` and `calc(100vw - 32px)` far more often than it is prose, so
# it is left to review rather than guessed at by a grep.
#
# Literal -e patterns rather than a -P class, because git is not always built
# with PCRE. This script is excluded from its own scan for the usual reason.
echo "checking for em dashes…"
dashes=$(git grep -In -e '—' -e '–' -- . \
  ':(exclude)third_party/**' ':(exclude)scripts/check-repo-hygiene.sh' \
  ':(exclude)package-lock.json' 2>/dev/null || true)
if [ -n "$dashes" ]; then
  note "an em or en dash is used where a comma belongs:"
  printf '%s\n' "$dashes" | cut -c1-160 | sed 's/^/    /'
fi

# --- source files open with code ----------------------------------------------
# A file opens with code, or a few comment lines saying what it is for, never an
# essay: a GitHub preview shows only the top of a file. Counted up to the first
# line of code, so a short header plus the first item's doc fits in 5. The two
# exceptions document a grammar and a file layout that the code cannot show.
echo "checking file opening comments…"
headers=$(git ls-files -- 'src/**' 'plugins/**' 'crates/**' 'src-tauri/**' 2>/dev/null \
  | grep -E '\.(ts|vue|rs|js|mjs|cjs|scss)$' \
  | grep -vE '(\.d\.ts$|/vendor/|/generated/|/catalogue/|^src/params/parse\.ts$|^crates/fundacad-format/src/container\.rs$)' \
  | xargs awk '
      function report() { if (f != "" && n > 5) print "    " f ": " n " comment lines before the first line of code" }
      FNR == 1 { report(); f = FILENAME; n = 0; inblock = 0; done = 0 }
      done { next }
      { sub(/\r$/, "") }
      FNR == 1 && /^[ \t]*<script/ { next }
      inblock { n++; if (index($0, "*/") || index($0, "-->")) inblock = 0; next }
      /^[ \t]*$/ { next }
      /^[ \t]*(\/\/|#!)/ { n++; next }
      /^[ \t]*\/\*/ { n++; s = $0; sub(/^[ \t]*\/\*/, "", s); if (!index(s, "*/")) inblock = 1; next }
      /^[ \t]*<!--/ { n++; if (!index($0, "-->")) inblock = 1; next }
      { done = 1 }
      END { report() }
    ')
if [ -n "$headers" ]; then
  note "a file opens with a comment essay, keep what it is for to a line or two above the code:"
  printf '%s\n' "$headers"
fi

if [ "$fail" -ne 0 ]; then
  echo
  echo "Repo hygiene FAILED. Untrack with:  git rm --cached <path>"
  echo "and add it to .gitignore. If a path is legitimate, allow it in this script."
  exit 1
fi
echo "repo hygiene OK"
