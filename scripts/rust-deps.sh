#!/bin/sh
# rust-deps.sh: builds one set of compiled Rust dependencies, then drops the workspace members, so
# that what stays in the target dir's profile directory is worth storing. CI caches each set
# (.github/actions/rust); the commands are those of the jobs that restore it.
# Usage: scripts/rust-deps.sh dev|release|ci
#   dev      test host and `windows` example; leaves <target dir>/debug
#   release  the app; leaves <target dir>/release
#   ci       the app and clippy of the shipped crates; leaves <target dir>/ci
# Env: KIRA_CARGO_TARGET (see scripts/cargo.sh).
set -eu
cd "$(dirname "$0")/.."

case "${1:-}" in
  dev)
    sh scripts/cargo.sh build --locked -p kira-testhost@0.0.0 -p windows@0.0.0
    ;;
  release)
    sh scripts/cargo.sh build --release --locked -p kira-app@0.0.0
    ;;
  ci)
    sh scripts/cargo.sh build --profile ci --locked -p kira-app@0.0.0
    sh scripts/cargo.sh lint --profile ci --locked --all-targets --all-features -p kira-app@0.0.0
    ;;
  *)
    echo "usage: scripts/rust-deps.sh dev|release|ci" >&2
    exit 2
    ;;
esac
sh scripts/cargo.sh clean --workspace --profile "$1"
