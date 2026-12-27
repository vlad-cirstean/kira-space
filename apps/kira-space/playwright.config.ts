import { defineConfig, devices } from '@playwright/test';

// The phone app and its pictures, the one part a browser still runs. The GPUI app's UI specs are
// `playwright.gpui.config.ts`.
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
    // Presentation screenshots (`bun run screenshots`); parallel: each shot writes its own files,
    // byte-identical to serial.
    {
      name: 'screenshots',
      testDir: './tests/screenshots',
      // The app's own shots run on `playwright.gpui.config.ts`.
      testMatch: '**/phone.shot.ts',
      use: { browserName: 'webkit' },
      fullyParallel: true,
      workers: 3,
      retries: 0,
    },
  ],
});
