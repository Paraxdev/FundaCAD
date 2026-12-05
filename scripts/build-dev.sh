#!/usr/bin/env bash
# Builds the FundaCAD 2 engine and native GPUI application.
set -euo pipefail

repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$repo"

profile=debug
cargo_args=()
case "${1:-}" in
  "") ;;
  --release)
    profile=release
    cargo_args+=(--release)
    ;;
  -h|--help)
    echo "usage: $0 [--release]"
    exit 0
    ;;
  *)
    echo "usage: $0 [--release]" >&2
    exit 2
    ;;
esac

echo "Building the FundaCAD engine ($profile)..."
cargo build --locked -p fundacad-cli "${cargo_args[@]}"

echo "Building the FundaCAD 2 app ($profile)..."
CARGO_TARGET_DIR="$repo/target" \
  cargo build --locked --manifest-path crates/fundacad-app/Cargo.toml "${cargo_args[@]}"

cat <<EOF

Build complete.
  Engine: $repo/target/$profile/fundacad-engine
  App:    $repo/target/$profile/fundacad-app

Run it with:
  "$repo/target/$profile/fundacad-app"
EOF
