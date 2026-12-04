import { join } from 'node:path';
import { test as base } from '@playwright/test';
import { dumpComputedStyles } from '@workbench/testing/ui/styleProbe';
import { dumpUiInventory, installUiInventory } from '@workbench/testing/ui/uiInventory';

// 2026-09-22: the day the committed ADE fixtures are anchored to.
const FIXED_NOW = 1_790_070_000_000;

import { type MobileServer, startMobileServer } from './support/mockServer';

// `server` is the scripted phone backend; `app` opens the phone app against it.
interface Fixtures {
  app: () => Promise<void>;
  styleProbe: undefined;
  uiInventory: undefined;
}
interface WorkerFixtures {
  server: MobileServer;
}

export const test = base.extend<Fixtures, WorkerFixtures>({
  // `KIRA_STYLE_PROBE` names a directory: dump computed styles at teardown, before the page closes.
  styleProbe: [
    async ({ page }, use, testInfo) => {
      await use(undefined);
      const dir = process.env.KIRA_STYLE_PROBE;
      if (!dir || page.isClosed()) return;
      const slug = testInfo.titlePath.join('--').replace(/[^\w.-]+/g, '_');
      await dumpComputedStyles(page, join(dir, `${slug}.json`));
    },
    { auto: true },
  ],
  // `KIRA_UI_INVENTORY` names a directory: record elements per page, crops per signature.
  uiInventory: [
    async ({ page }, use, testInfo) => {
      const dir = process.env.KIRA_UI_INVENTORY;
      if (dir) await installUiInventory(page);
      await use(undefined);
      if (!dir || page.isClosed()) return;
      const slug = testInfo.titlePath.join('--').replace(/[^\w.-]+/g, '_');
      await dumpUiInventory(page, dir, slug, 1, testInfo.file);
    },
    { auto: true },
  ],
  server: [
    // biome-ignore lint/correctness/noEmptyPattern: Playwright requires a literal destructuring pattern here, even with no fixture deps.
    async ({}, use) => {
      const server = await startMobileServer();
      await use(server);
      await server.close();
    },
    { scope: 'worker' },
  ],
  app: async ({ page, server }, use) => {
    server.reset();
    await use(async () => {
      await page.clock.install({ time: FIXED_NOW });
      await page.clock.resume();
      await page.goto(server.url);
    });
  },
});

export { expect } from '@playwright/test';
