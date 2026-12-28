#!/bin/sh
# cargo.sh — the only way agents, hooks and scripts run cargo on apps/kira-space-gpui.
# Usage: scripts/cargo.sh <cargo args>       plain cargo on the shared target dir
#        scripts/cargo.sh lint <check args>  `cargo check` with clippy-driver, warnings denied
#        scripts/cargo.sh target-dir         prints the shared target dir
# Compiling and fetching subcommands wait at the compile gate (build-gate.sh). Start a long-lived
# binary directly, never through `run`: it would keep the gate.
# Acts on the worktree the caller stands in. Env: KIRA_CARGO_TARGET (shared target dir),
# MACOSX_DEPLOYMENT_TARGET (macOS only, default 26.0).
#
# Worktrees share one target dir so dependencies build once. Cargo alone would give two worktrees
# the same artefact for a member crate and pass a broken tree as fresh. The wrapper's path, one per
# worktree, is part of a member's artefact hash and not of a dependency's.
set -eu

# A hook in a linked worktree exports these; they would answer for the main checkout.
unset GIT_DIR GIT_INDEX_FILE GIT_WORK_TREE
gate="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)/build-gate.sh"
ws="$(git rev-parse --show-toplevel)/apps/kira-space-gpui"
export CARGO_TARGET_DIR="${KIRA_CARGO_TARGET:-${XDG_CACHE_HOME:-$HOME/.cache}/kira-cargo-target}"

# wrapper <name> <line>: writes the script once; concurrent calls never see half a file.
wrapper() {
  w="$ws/.wrappers/$1"
  want="$(printf '#!/bin/sh\n%s' "$2")"
  if [ ! -x "$w" ] || [ "$(cat "$w")" != "$want" ]; then
    mkdir -p "$ws/.wrappers"
    printf '%s\n' "$want" >"$w.$$"
    chmod +x "$w.$$"
    mv "$w.$$" "$w"
  fi
  export RUSTC_WORKSPACE_WRAPPER="$w"
}

# Every call on macOS: the bundle and clippy must show build scripts the same value to share them.
[ "$(uname -s)" != Darwin ] || export MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-26.0}"

gated=""
case "${1:-}" in
  check | c | build | b | test | t | run | r | bench | doc | d | lint | fetch) gated=1 ;;
esac

case "${1:-}" in
  target-dir)
    echo "$CARGO_TARGET_DIR"
    exit
    ;;
  clippy | fix)
    echo "cargo.sh: cargo $1 replaces the worktree wrapper; use 'lint'" >&2
    exit 2
    ;;
  lint)
    shift
    # shellcheck disable=SC2016
    wrapper clippy 'exec clippy-driver "$@"'
    export CARGO_BUILD_WARNINGS=deny
    set -- check "$@"
    ;;
  *)
    # shellcheck disable=SC2016
    wrapper rustc 'exec "$@"'
    ;;
esac

# Cargo.toml names patched crates by path; expand what is missing before any cargo call reads it.
[ ! -f "$ws/patches/crates.txt" ] || sh "$ws/../../scripts/patched-crates.sh"

# rustup picks the pinned toolchain from the working directory.
cd "$ws"
[ -z "$gated" ] || exec sh "$gate" build cargo "$@"
exec cargo "$@"
