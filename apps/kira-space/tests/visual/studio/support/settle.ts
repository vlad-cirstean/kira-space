import type { Page } from '@playwright/test';
import { onWeb } from '@workbench/testing/ui/driver/web';
import { expect, type UiPage } from '../../../ui/fixtures';

// On a starved runner glyphs paint late, so toHaveScreenshot never gets a stable pair.
export async function settleFonts(target: UiPage): Promise<void> {
  await onWeb(target, loaded);
}

async function loaded(page: Page): Promise<void> {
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
