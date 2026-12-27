#!/bin/sh
# rust-check.sh — every check of apps/kira-space-gpui: format, crate rules, unused dependencies,
# clippy, tests and the generated wire code.
# Usage: scripts/rust-check.sh [--fmt | --check | --quick | --generated] [crate...]
#   --fmt        format only (pre-commit)
#   --check      format and `cargo check`, tests compiled too (pre-push)
#   --quick      no tests and no generated code
#   --generated  only the generated code, for a change of the Go types or schemas behind it
# Named crates limit format, clippy and tests to them and the crates depending on them.
set -eu

# A hook in a linked worktree exports these; they would answer for the main checkout.
unset GIT_DIR GIT_INDEX_FILE GIT_WORK_TREE
cd "$(git rev-parse --show-toplevel)"

mode=all
case "${1:-}" in
  --fmt) mode=fmt && shift ;;
  --check) mode=check && shift ;;
  --quick) mode=quick && shift ;;
  --generated) mode=generated && shift ;;
  --*)
    echo "rust-check: unknown option $1" >&2
    exit 2
    ;;
esac

# What flatc writes; genwire's own output is compared by `genwire -check`.
FLATC_PATHS="apps/kira-space-gpui/crates/kira-wire/src/generated apps/kira-space/internal/page/wire
apps/kira-space/internal/gitwire packages/shared/protocol/wire packages/git-ipc/src/generated"

flatc_state() {
  # shellcheck disable=SC2086
  git ls-files -co --exclude-standard -z -- $FLATC_PATHS | xargs -0 sha256sum | sort -k2
}

check_generated() {
  before="$(flatc_state)"
  sh scripts/generate-wire.sh
  after="$(flatc_state)"
  if [ "$before" != "$after" ]; then
    echo "rust-check: flatc output was stale; it is regenerated now, review and commit it" >&2
    git status --short >&2
    exit 1
  fi
  sh scripts/build-gate.sh build go run -tags server ./apps/kira-space/cmd/genwire -check
}

if [ "$mode" = generated ]; then
  check_generated
  exit 0
fi

if [ $# -gt 0 ]; then
  names="$(bun scripts/checks/crates.ts dependents "$@")"
  select=""
  # A member is named with its version: a registry crate may share its name (`windows`).
  # fmt knows members only and takes the bare name.
  fmt_select=""
  for n in $names; do
    select="$select -p $n@0.0.0"
    fmt_select="$fmt_select -p $n"
  done
else
  select="--workspace"
  fmt_select="--all"
fi

# shellcheck disable=SC2086
sh scripts/cargo.sh fmt --check $fmt_select
[ "$mode" = fmt ] && exit 0
# Expanded crates are never edited in place.
sh scripts/patched-crates.sh verify
# The gate's flags: others would make cargo build a second variant of every artefact.
if [ "$mode" = check ]; then
  # shellcheck disable=SC2086
  exec sh scripts/cargo.sh check --locked --all-targets --all-features $select
fi
bun scripts/checks/crates.ts
shear="$(sh scripts/install-cargo-shear.sh)"
# cargo-shear reads full metadata offline: every locked crate, other platforms' included.
sh scripts/cargo.sh fetch --locked
(cd apps/kira-space-gpui && "$shear" --offline --locked)
# Every feature, so that no gated code or test is left out.
# shellcheck disable=SC2086
sh scripts/cargo.sh lint --locked --all-targets --all-features $select
[ "$mode" = quick ] && exit 0
# The sidecar tests serve the built phone page.
[ -d apps/kira-space/frontend/dist-mobile/assets ] || sh scripts/build-gate.sh build bun run build:mobile
# shellcheck disable=SC2086
sh scripts/cargo.sh test --locked --all-features --no-fail-fast --tests $select
check_generated
