#!/bin/sh
# test-ui-gpui.sh — builds kira-testhost and runs the UI specs on it, without a browser.
# Usage: scripts/test-ui-gpui.sh [--blank] [playwright test args...]
# Env: KIRA_UI_SHARD=<n>/<total> runs that part of a full run; shard 1 also runs the timed specs.
set -eu
cd "$(git rev-parse --show-toplevel)"

for arg in "$@"; do
  shift
  if [ "$arg" = --blank ]; then
    export KIRA_UI_BLANK=1
  else
    set -- "$@" "$arg"
  fi
done

# Every worktree links the binary to the same path of the shared target dir, so this one runs its
# own link to it, taken before another build can replace it: the exclusive gate keeps builds out.
KIRA_TESTHOST="$PWD/apps/kira-space-gpui/.wrappers/kira-testhost"
export KIRA_TESTHOST
# shellcheck disable=SC2016
sh scripts/build-gate.sh batch sh -euc '
  sh scripts/cargo.sh build --locked -p kira-testhost@0.0.0
  built="$(sh scripts/cargo.sh target-dir)/debug/kira-testhost"
  mkdir -p "$(dirname "$KIRA_TESTHOST")"
  # mv refuses two links to one file, so an unchanged build is left as it is.
  [ "$built" -ef "$KIRA_TESTHOST" ] && exit 0
  ln -f "$built" "$KIRA_TESTHOST.$$" 2>/dev/null || cp "$built" "$KIRA_TESTHOST.$$"
  mv -f "$KIRA_TESTHOST.$$" "$KIRA_TESTHOST"
'
if [ "${KIRA_UI_BLANK:-}" != 1 ]; then
  run='node_modules/.bin/playwright test --config=apps/kira-space/playwright.gpui.config.ts'
  # Named arguments, and the look and shot runs, stay one run.
  [ $# -eq 0 ] && [ -z "${KIRA_LOOK:-}${KIRA_SHOTS:-}" ] || exec $run "$@"
  # The timed specs run alone, after the rest and whatever its result.
  status=0
  shard="${KIRA_UI_SHARD:-}"
  KIRA_UI_TIMED=skip $run ${shard:+"--shard=$shard"} || status=$?
  # The timed specs are never split, so exactly one shard runs them all.
  case "$shard" in
    '' | 1/*) KIRA_UI_TIMED=only sh scripts/build-gate.sh batch $run || status=$? ;;
  esac
  exit "$status"
fi

# A blank run is read from its report: what passed, and what failed outside `expect`.
report="$(mktemp)"
trap 'rm -f "$report"' EXIT
PLAYWRIGHT_JSON_OUTPUT_NAME="$report" node_modules/.bin/playwright test \
  --config=apps/kira-space/playwright.gpui.config.ts --reporter=line,json "$@" || true
bun scripts/checks/blankReport.ts "$report"
