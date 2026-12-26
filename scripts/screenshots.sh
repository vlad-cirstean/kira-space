#!/bin/sh
# screenshots.sh — writes every site shot into screenshots/: the phone app in WebKit, then the app
# from the pixels kira-testhost renders. Extra args go to both Playwright runs.
set -eu
cd "$(git rev-parse --show-toplevel)"
bun run build:mobile
bunx playwright test --config=apps/kira-space/playwright.config.ts --project=screenshots "$@"
KIRA_SHOTS=1 sh scripts/test-ui-gpui.sh "$@"
