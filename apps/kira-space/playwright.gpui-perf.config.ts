import { defineConfig } from '@playwright/test';
import base from './playwright.gpui.config';

// Budgets on the GPUI test host, timed: one worker, release host (`scripts/bench-gpui.sh ui`).
export default defineConfig({
  ...base,
  testDir: './tests/perf/gpui',
  globalSetup: undefined,
  globalTeardown: undefined,
  projects: undefined,
  grepInvert: undefined,
  workers: 1,
  fullyParallel: false,
  timeout: 600_000,
});
