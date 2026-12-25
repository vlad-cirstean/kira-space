import type { UiLocator, UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import { nativeTitle } from '@workbench/testing/ui/webOnly';

export const tooltipContent = (page: UiPage): UiLocator =>
  page.locator('[data-slot="tooltip-content"]');

/**
 * One hover's visibility-wait window, tuned against reka 2.10: a hover not open within it never
 * opens, so retry.
 */
const ATTEMPT_TIMEOUT_MS = 600;

/**
 * Hovers `trigger`, asserts the tooltip shows `text` (toContainText: reka renders a hidden mirror
 * span). Retries after moving the pointer: reka opens on `pointermove`.
 */
export async function assertTooltipShows(
  page: UiPage,
  trigger: UiLocator,
  text: string | RegExp,
  timeoutMs = 1_000,
  /** Skips the actionability wait, which a disabled trigger never passes. */
  force = false,
): Promise<void> {
  const content = tooltipContent(page);
  const deadline = Date.now() + Math.max(timeoutMs, 4_000);
  for (;;) {
    await page.mouse.move(4, 4);
    await trigger.hover({ force });
    try {
      await expect(content).toBeVisible({ timeout: ATTEMPT_TIMEOUT_MS });
      break;
    } catch (err) {
      if (Date.now() >= deadline) throw err;
    }
  }
  await expect(content).toContainText(text, { timeout: timeoutMs });
}

/** Why a cut value is cut: the badge's or the cell's own tip. */
export const CUT_TIP = /Value truncated at 64(\.0)? KB/;

/** A grid cell's tip: the browser's own `title` on the web, a hover card elsewhere. */
export async function assertCellTipShows(
  page: UiPage,
  cell: UiLocator,
  text: RegExp,
): Promise<void> {
  if ((await nativeTitle(cell)) === null) await assertTooltipShows(page, cell, text);
  else await expect(cell).toHaveAttribute('title', text);
}
