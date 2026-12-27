import { resolve } from 'node:path';
import { defineConfig } from '@playwright/test';

// `KIRA_LOOK=update` or `baseline` asks for the committed GPUI look: the run dumps to the default
// directory, and `lookTeardown` rewrites or compares. Workers inherit both variables.
if (process.env.KIRA_LOOK === 'update' || process.env.KIRA_LOOK === 'baseline') {
  process.env.KIRA_LOOK_BASELINE = process.env.KIRA_LOOK;
  process.env.KIRA_LOOK = resolve(__dirname, '../../node_modules/.cache/kira-look');
}

// No browser is launched: every spec runs on `kira-testhost`.

/** Frame-gap budgets, which read another test's CPU use as the app's own stall: `test-ui-gpui.sh`
 * runs these after the rest, one at a time (`KIRA_UI_TIMED`). Unset runs everything together. A
 * `@timed` tag adds a test; `grep` reads the file path too. */
const TIMED = /studio\/console-large-result\.spec\.ts|@timed\b/;
const timed = process.env.KIRA_UI_TIMED;

export default defineConfig({
  testDir: './tests/ui',
  ...(timed === 'only' && { grep: TIMED }),
  globalSetup: '../../packages/workbench/src/testing/ui/lookSetup.ts',
  globalTeardown: '../kira-space-gpui/specs/look/teardown.ts',
  // A look run draws the states of the `visual` specs; see `specs/look/compare.ts`. A shot run
  // writes the site's pictures (`bun run screenshots`); the phone shots stay on the web config.
  projects: process.env.KIRA_LOOK
    ? [{ name: 'look', testDir: './tests/visual' }]
    : process.env.KIRA_SHOTS
      ? [
          {
            name: 'screenshots',
            testDir: './tests/screenshots',
            testMatch: '**/*.shot.ts',
            testIgnore: '**/phone.shot.ts',
          },
        ]
      : undefined,
  ...(timed === 'skip' && { grepInvert: TIMED }),
  workers: timed === 'only' ? 1 : '100%',
  fullyParallel: true,
  retries: 0,
  timeout: 60_000,
  reporter: 'line',
  // A run clears its output directory: the timed one keeps the failures of the run before it.
  outputDir: timed === 'only' ? 'test-results/timed' : 'test-results',
});
