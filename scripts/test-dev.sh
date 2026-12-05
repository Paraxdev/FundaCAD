#!/usr/bin/env bash
# Runs one intentional test scope without asking Cargo to link every integration target.
set -euo pipefail

repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
usage() {
  cat <<'EOF'
usage: scripts/test-dev.sh [--dry-run] [--bounded] <scope> [arguments]

scopes:
  lib <crate> [filter]         core, geom or mcp library tests
  geom <target> [filter]       one geometry integration-test executable
  mcp <target> [filter]        one MCP integration target using no real engine
  mcp-engine <target> [filter] build the current engine, then run one MCP target
  app [filter]                 native app tests, optionally filtered by name
  workspace                    full root-workspace test suite

--bounded runs Linux builds in a systemd user scope. Override its defaults with
FUNDACAD_TEST_MEMORY_MAX, FUNDACAD_TEST_SWAP_MAX, and FUNDACAD_TEST_CPU_QUOTA.
EOF
}

dry_run=false
bounded=false
while [[ $# -gt 0 ]]; do
  case "$1" in
    --dry-run) dry_run=true ;;
    --bounded) bounded=true ;;
    -h|--help) usage; exit 0 ;;
    --*) usage >&2; exit 2 ;;
    *) break ;;
  esac
  shift
done

scope=${1:-}
[[ -n $scope ]] || { usage >&2; exit 2; }
shift

run_command() {
  local run=(env "CARGO_TARGET_DIR=$repo/target" "$@")
  if $bounded; then
    command -v systemd-run >/dev/null || { echo "systemd-run is required for --bounded" >&2; exit 1; }
    run=(systemd-run --user --scope --quiet
      -p "MemoryMax=${FUNDACAD_TEST_MEMORY_MAX:-16G}"
      -p "MemorySwapMax=${FUNDACAD_TEST_SWAP_MAX:-2G}"
      -p "CPUQuota=${FUNDACAD_TEST_CPU_QUOTA:-400%}"
      -- "${run[@]}")
  fi
  printf 'Running:'
  printf ' %q' "${run[@]}"
  printf '\n'
  $dry_run || { cd "$repo"; "${run[@]}"; }
}

case "$scope" in
  lib)
    crate=${1:-}
    case "$crate" in core|geom|mcp) ;; *) usage >&2; exit 2 ;; esac
    shift
    args=(cargo test --locked -p "fundacad-$crate" --lib)
    [[ $# -eq 0 ]] || args+=(-- "$@")
    run_command "${args[@]}"
    ;;
  geom|mcp|mcp-engine)
    target=${1:-}
    [[ -n $target ]] || { usage >&2; exit 2; }
    shift
    if [[ $scope == mcp-engine ]]; then
      run_command cargo build --locked -p fundacad-cli
      package=fundacad-mcp
    else
      package="fundacad-$scope"
    fi
    args=(cargo test --locked -p "$package" --test "$target")
    [[ $# -eq 0 ]] || args+=(-- "$@")
    run_command "${args[@]}"
    ;;
  app)
    args=(cargo test --locked --manifest-path crates/fundacad-app/Cargo.toml)
    [[ $# -eq 0 ]] || args+=(-- "$@")
    run_command "${args[@]}"
    ;;
  workspace)
    [[ $# -eq 0 ]] || { usage >&2; exit 2; }
    run_command cargo test --locked --workspace --features fundacad-engine/ws
    ;;
  *) usage >&2; exit 2 ;;
esac
