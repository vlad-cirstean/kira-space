import type { Page } from '@playwright/test';
import { expect } from '../../../ui/fixtures';

// On a starved runner the glyphs paint late, so two consecutive captures differ and
// toHaveScreenshot never gets a stable pair.
export async function settleFonts(page: Page): Promise<void> {
  await expect
    .poll(() => page.evaluate(() => [...document.fonts].every((f) => f.status !== 'loading')), {
      timeout: 30_000,
    })
    .toBe(true);
  await page.evaluate(
    () =>
      new Promise<void>((resolve) => {
        document.fonts.ready.then(() => requestAnimationFrame(() => resolve()));
      }),
  );
}
