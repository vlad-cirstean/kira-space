import { defineConfig, devices } from '@playwright/test';

// Titles of tests with a real-millisecond wall-clock assertion (budgets, perf, the slick-grid
// "150ms sandbox gate" pair, console-large-result frame gaps, which hit 500-720 ms under sharded
// CPU contention). `ui-timing` selects exactly these; `ui` excludes them, so nothing runs twice.
const wallClockBudgetTitles =
  /150ms sandbox gate|interaction budgets|perf tripwires|stays responsive|cancels on Stop without a freeze/;

// One config for the one app: every project runs the same test build (`bun run build:test`) or
// `-tags server` binary. `browserName: 'webkit'` matches the packaged embed (WKWebView, WebKitGTK);
// install via docs/DEV_ENVIRONMENT.md.
export default defineConfig({
  // Pool size; a project's own `workers` can only narrow it.
  workers: '100%',
  // One CI retry absorbs shared-runner noise while a flaky test still shows "flaky"; 0 locally for
  // the fastest failure signal.
  retries: process.env.CI ? 1 : 0,
  timeout: 60_000,
  reporter: 'line',
  use: { screenshot: 'only-on-failure', trace: 'on-first-retry' },
  outputDir: 'test-results',
  projects: [
    {
      name: 'ui',
      testDir: './tests/ui',
      testIgnore: ['studio/budgets.spec.ts', 'studio/perf.spec.ts', 'ade-v2-retention.spec.ts'],
      grepInvert: wallClockBudgetTitles,
      use: { browserName: 'webkit' },
      fullyParallel: true,
      workers: '100%',
    },
    // grid-copy-menu.spec.ts reads the real clipboard, which only Chromium allows; `ui` (WebKit)
    // runs it against a recorder (studio/support/clipboard.ts).
    {
      name: 'ui-clipboard',
      testDir: './tests/ui',
      testMatch: [
        'studio/grid-copy-menu.spec.ts',
        'studio/grid-clipboard-roundtrip.spec.ts',
        'studio/grid-clipboard-bytes.spec.ts',
        'studio/grid-copy-insert.spec.ts',
        'studio/native-copy.spec.ts',
      ],
      use: { browserName: 'chromium' },
      fullyParallel: true,
      workers: '100%',
    },
    // ade-v2-retention.spec.ts reads Chromium DOM counters over CDP and forces GC, which WebKit
    // lacks.
    {
      name: 'ui-heap',
      testDir: './tests/ui',
      testMatch: ['ade-v2-retention.spec.ts'],
      use: { browserName: 'chromium' },
      fullyParallel: true,
      workers: '100%',
    },
    // Wall-clock specs measure real milliseconds, so they run alone and serially after `ui`. CI
    // passes `--no-deps` (pr.yml); locally run `bun run test:ui:timing` on an idle host.
    {
      name: 'ui-timing',
      testDir: './tests/ui',
      testMatch: [
        'studio/budgets.spec.ts',
        'studio/perf.spec.ts',
        'studio/slick-grid.spec.ts',
        'studio/console-large-result.spec.ts',
      ],
      grep: wallClockBudgetTitles,
      use: { browserName: 'webkit' },
      fullyParallel: false,
      workers: 1,
      dependencies: ['ui'],
    },
    {
      name: 'ipc-frontend',
      testDir: './tests/ipc',
      testMatch: '**/*.frontend.spec.ts',
      fullyParallel: true,
      workers: '100%',
    },
    // The phone app, on a phone-sized iOS (WebKit) profile.
    {
      name: 'mobile-ios',
      testDir: './tests/mobile',
      testIgnore: 'insecure-origin.spec.ts',
      use: { ...devices['iPhone 15'] },
      fullyParallel: true,
    },
    // insecure-origin.spec.ts needs a non-loopback host name (not a secure context), a Chromium
    // launch arg, so it gets its own project.
    {
      name: 'mobile-insecure',
      testDir: './tests/mobile',
      testMatch: 'insecure-origin.spec.ts',
      use: {
        ...devices['iPhone 15'],
        browserName: 'chromium',
        launchOptions: { args: ['--host-resolver-rules=MAP kira-lan.test 127.0.0.1'] },
      },
    },
    // Real Go server (-tags server), real SQLite/git/PTY/adapters; fake claude/gh. Chromium. Only
    // what cannot split at the IPC boundary stays (boot, multi-window routing, keystroke order,
    // real Docker and databases). Each test gets its own homes and port.
    {
      name: 'e2e-real',
      testDir: './tests/e2e-real',
      use: { browserName: 'chromium' },
      fullyParallel: true,
      workers: 2,
    },
    // Pixel-diff tiers, own projects: fully parallel since nothing degrades under CPU contention.
    // `animations: 'disabled'` freezes CSS animations; `stylePath` collapses font stacks to a
    // generic keyword, removing fontconfig ambiguity on the CI image, the sole baseline authority
    // (not applied to `ui`, whose font-roles spec wants real stacks).
    {
      name: 'visual',
      testDir: './tests/visual',
      use: { browserName: 'webkit' },
      fullyParallel: true,
      workers: '100%',
      expect: {
        toHaveScreenshot: {
          animations: 'disabled',
          stylePath: './tests/visual/support/pin-fonts.css',
        },
      },
    },
    // Presentation screenshots (`bun run screenshots`); `.shot.ts` keeps them out of `ui` and
    // `visual`. Parallel: each shot writes its own files, byte-identical to serial.
    {
      name: 'screenshots',
      testDir: './tests/screenshots',
      testMatch: '**/*.shot.ts',
      use: { browserName: 'webkit' },
      fullyParallel: true,
      workers: 3,
      retries: 0,
    },
  ],
});
