import type { UiLocator, UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';

/**
 * Reka's radio checks from a `setTimeout(0)` after arrow focus, only while the arrow is down. Hold
 * until `target` is checked.
 */
export async function pressArrow(
  page: UiPage,
  key: 'ArrowUp' | 'ArrowDown',
  target: UiLocator,
): Promise<void> {
  await page.keyboard.down(key);
  try {
    await expect(target).toHaveAttribute('aria-checked', 'true');
  } finally {
    await page.keyboard.up(key);
  }
}
