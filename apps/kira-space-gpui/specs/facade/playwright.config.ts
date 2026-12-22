import { defineConfig } from '@playwright/test';

// Web specs against the GPUI grid: no browser, no web server. `KIRA_POC_HOST` picks the host.
export default defineConfig({
  testDir: '.',
  workers: 1,
  timeout: 120_000,
  reporter: 'line',
  outputDir: '/tmp/gpui-facade-results',
});
