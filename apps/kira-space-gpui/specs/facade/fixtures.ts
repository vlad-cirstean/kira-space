// The `relaunch` fixture of `apps/kira-space/tests/ui/fixtures.ts`, giving a facade page instead of
// a browser one.

import { test as base, type Page } from '@playwright/test';
import { FacadePage } from './page';

interface LaunchOptions {
  control?: readonly unknown[];
  stream?: readonly unknown[];
}

// The shared scenarios are typed for a browser page; the facade gives only what they call.
export type Relaunch = (options?: LaunchOptions) => Promise<{ window: Page }>;

export const studioTest = base.extend<{ relaunch: Relaunch }>({
  // biome-ignore lint/correctness/noEmptyPattern: Playwright reads the fixture names from it.
  relaunch: async ({}, use) => {
    const pages: FacadePage[] = [];
    await use(async () => {
      const page = new FacadePage();
      pages.push(page);
      return { window: page as unknown as Page };
    });
    for (const page of pages) await page.close();
  },
});
