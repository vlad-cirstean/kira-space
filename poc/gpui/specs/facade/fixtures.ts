// The `relaunch` fixture of `apps/kira-space/tests/ui/fixtures.ts`, giving a facade page instead of
// a browser one.

import { test as base } from '@playwright/test';
import { FacadePage } from './page';

export { expect } from '@playwright/test';

export interface LaunchOptions {
  control?: readonly unknown[];
  stream?: readonly unknown[];
}

export type Relaunch = (options?: LaunchOptions) => Promise<{ window: FacadePage }>;

export const studioTest = base.extend<{ relaunch: Relaunch }>({
  // biome-ignore lint/correctness/noEmptyPattern: Playwright reads the fixture names from it.
  relaunch: async ({}, use) => {
    const pages: FacadePage[] = [];
    await use(async () => {
      const page = new FacadePage();
      pages.push(page);
      return { window: page };
    });
    for (const page of pages) await page.close();
  },
});
