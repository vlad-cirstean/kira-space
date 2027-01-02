#!/bin/sh
# phase-check.sh — every check the git hooks leave out, run at each phase end: all rule checks,
# golangci-lint (root and nested modules), Go and TS dead code, import cycles, licences, the look
# compare's self-check, duplication, Go tests, crate rules, cargo-shear, clippy, Rust tests, the
# generated wire code. Flow tests run against the pending list.
# Stamped: an unchanged member is skipped.
# Usage: bun run check:phase [base]
# `base` is the phase's start commit and scopes the Go tests, nested lint and Rust; without it the
# merge base with origin/main.
set -eu

# A hook in a linked worktree exports these; tests that run git in temp repos then fail.
unset GIT_DIR GIT_INDEX_FILE GIT_WORK_TREE
cd "$(git rev-parse --show-toplevel)"
. scripts/hook-scope.sh

base="${1:-$(git merge-base HEAD origin/main)}"
base="$(git rev-parse --verify "$base^{commit}")"
FILES="$({
  git diff --name-only --diff-filter=ACMRD "$base"
  git ls-files --others --exclude-standard
} | sort -u)"

bun scripts/lint-rules.ts
bun scripts/lint-all.ts go dead cycles dead-go licenses
# The look compare finds what it is seeded with; it needs no build.
bun apps/kira-space-gpui/specs/look/compare.ts --self-check
# Duplication ratchet (jscpd, dupl, family counts): lower-only baseline.
stamped dup --skips "$NO_DOCS" --installed --go -- 'bun run lint:dup'

# Nested modules (apps/*/tests/claude) lint on their own; their tests are opt-in and cost tokens.
NESTED="$(nested_go_mods "$FILES" | while read -r m; do if [ -d "$m" ]; then echo "$m"; fi; done)"
if [ -n "$NESTED" ]; then
  sh scripts/install-golangci-lint.sh
  for m in $NESTED; do
    stamped "golangci-$m" --skips "$NO_DOCS" --go -- "cd $m && $(go env GOPATH)/bin/golangci-lint run"
  done
fi

# A directory whose Go files were all deleted is no package.
DIRS="$(go_dirs "$FILES" | while read -r d; do if ls "$d"/*.go >/dev/null 2>&1; then echo "$d"; fi; done)"
# Container packages need Docker and run in CI; test the rest.
# shellcheck disable=SC2086
TESTDIRS="$(echo $DIRS | tr ' ' '\n' | grep . | grep -Ev '/internal/adapters/|/internal/ipcfixture|/flows/dockerflow|/flows/dbflow' | tr '\n' ' ' || true)"
# -p 1: packages that bind dbmcp fixed port 8766 collide in parallel. The command is part of the
# digest, so a scoped run never stands for a wider one.
# shellcheck disable=SC2086
# The test build's packages hold no file without their tag, so a plain run refuses them.
SEAM=./apps/kira-space/internal/testseam
# The flow tests run on the Rust backend, where listed ones fail: only against the pending list.
FLOWRE='^\./apps/kira-space/internal/(flows/|flowharness/wireapp$)'
FLOWDIRS="$(echo $TESTDIRS | tr ' ' '\n' | grep -E "$FLOWRE" | tr '\n' ' ' || true)"
PLAINDIRS="$(echo $TESTDIRS | tr ' ' '\n' | grep . | grep -Ev "$FLOWRE" | grep -Ev "^$SEAM/[a-z]+$" | tr '\n' ' ' || true)"
GOTEST=""
[ -z "$PLAINDIRS" ] || GOTEST="go test -p 1 $PLAINDIRS"
case " $TESTDIRS" in
  *" $SEAM"*) GOTEST="go test -tags kiratest $SEAM/...${GOTEST:+ && $GOTEST}" ;;
esac
# shellcheck disable=SC2086
[ -z "$GOTEST" ] || stamped go-test --skips "$NO_DOCS" --go $GO_BUNDLES -- "$GOTEST"
# Needs KIRA_REFERENCE_DIR for the tests that start a runner or skip (docs/DEV_ENVIRONMENT.md).
# shellcheck disable=SC2086
[ -z "$FLOWDIRS" ] ||
  stamped flows-pending --skips "$NO_DOCS" --go --rust $GO_BUNDLES -- "bun run flows:compare pending $FLOWDIRS"

# GPUI app: the touched crates and their dependents. A Go type or a schema alone can still leave the
# generated wire code behind.
RUST="$(rust_targets "$FILES")"
# The real-window specs (`test:gpui:desktop`) boot through a session window, so they do not run.
if [ "$(uname)" = Linux ] && { [ -n "$RUST" ] || any "$FILES" '\.go$'; }; then
  echo "phase-check: held until P1027: real-window specs" >&2
fi
if [ -n "$RUST" ]; then
  [ "$RUST" = all ] && RUST=""
  # shellcheck disable=SC2086
  rust_stamped $RUST
elif any "$FILES" '\.(go|fbs)$'; then
  rust_stamped --generated
fi
