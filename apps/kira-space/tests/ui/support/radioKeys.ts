import { expect, type Locator, type Page } from '@playwright/test';

/**
 * Reka's radio checks from a `setTimeout(0)` after arrow focus, only while the arrow is down. Hold
 * until `target` is checked.
 */
export async function pressArrow(
  page: Page,
  key: 'ArrowUp' | 'ArrowDown',
  target: Locator,
): Promise<void> {
  await page.keyboard.down(key);
  try {
    await expect(target).toHaveAttribute('aria-checked', 'true');
  } finally {
    await page.keyboard.up(key);
  }
}
