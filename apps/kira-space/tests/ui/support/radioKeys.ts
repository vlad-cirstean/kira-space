import { expect, type Locator, type Page } from '@playwright/test';

/** Reka's radio checks a card from a `setTimeout(0)` after arrow focus, and only while the arrow is
 *  still down. Hold the key until `target` is checked, so a loaded host cannot release it first. */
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
