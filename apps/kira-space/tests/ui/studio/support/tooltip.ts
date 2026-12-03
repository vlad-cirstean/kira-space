import type { Locator, Page } from '@playwright/test';
import { expect } from '../../fixtures';

export const tooltipContent = (page: Page): Locator =>
  page.locator('[data-slot="tooltip-content"]');

/** A single hover's visibility-wait window, tuned against this app build (reka 2.10, delayDuration 400 ms): a hover not open within it essentially never opens, so a short window plus a re-hover beats one long window. */
const ATTEMPT_TIMEOUT_MS = 600;

/**
 * Hovers `trigger` and asserts the tooltip becomes visible with `text`. toContainText, not toHaveText: reka's TooltipContent renders a visually-hidden a11y mirror span, so a bare textContent read sees the text doubled. `timeoutMs` covers only the final content match (data still loading), not the open wait.
 * A plain hover can land dark for two reasons:
 * 1. reka's TooltipTrigger opens on `pointermove`, not `pointerenter`; a hover whose target coincides with the pointer's last position dispatches no event, so every attempt first moves to a neutral corner.
 * 2. A tree row's status dot (`Tooltip :disabled` just flipped false) needs a second hover cycle: waiting past `ATTEMPT_TIMEOUT_MS` (1000 ms) never opened it, while retrying at that window opened it on the 2nd attempt (8/8 runs); reka's delay/skip-delay timers interact with a longer poll.
 * A failed attempt retries with a fresh hover, bounded by an overall deadline.
 */
export async function assertTooltipShows(
  page: Page,
  trigger: Locator,
  text: string | RegExp,
  timeoutMs = 1_000,
): Promise<void> {
  const content = tooltipContent(page);
  const deadline = Date.now() + Math.max(timeoutMs, 4_000);
  for (;;) {
    await page.mouse.move(4, 4);
    await trigger.hover();
    try {
      await expect(content).toBeVisible({ timeout: ATTEMPT_TIMEOUT_MS });
      break;
    } catch (err) {
      if (Date.now() >= deadline) throw err;
    }
  }
  await expect(content).toContainText(text, { timeout: timeoutMs });
}
