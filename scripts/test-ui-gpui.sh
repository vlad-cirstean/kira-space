#!/bin/sh
# test-ui-gpui.sh — builds kira-testhost and runs the UI specs on it, without a browser.
# Usage: scripts/test-ui-gpui.sh [--blank] [playwright test args...]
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

sh scripts/cargo.sh build --locked -p kira-testhost@0.0.0
KIRA_TESTHOST="$(sh scripts/cargo.sh target-dir)/debug/kira-testhost"
export KIRA_TESTHOST
exec node_modules/.bin/playwright test --config=apps/kira-space/playwright.gpui.config.ts "$@"
