import type { Page } from '@playwright/test';
import { AUTO_REFRESH_COALESCE_MS } from '../../../../../packages/git-ui/src/state/refreshTiming';
import {
  TOOLTIP_DELAY_MS,
  TOOLTIP_SKIP_DELAY_MS,
} from '../../../../../packages/theme/src/components/ui/tooltip/timing';

/** Installs the fake clock after boot, then freezes it: app timers fire only when advanced.
 *  The git transport double keeps the real timers, so its replies still flow. */
export async function freezeClock(page: Page): Promise<void> {
  await page.clock.install();
  await page.clock.pauseAt(Date.now() + 10_000);
}

/** Runs out the auto-refresh coalesce window. */
export async function runCoalesceWindow(page: Page): Promise<void> {
  await page.clock.runFor(AUTO_REFRESH_COALESCE_MS);
}

// A thin wrapper over `page.clock.install()`, kept for the doc comment: the one
// non-obvious constraint below is written once instead of re-derived at each call site.

/**
 * Installs Playwright's fake clock, paused. Without the immediate `pauseAt` below, real time spent
 * on CDP round trips (e.g. `page.keyboard.type`'s per-character dispatches) keeps advancing the
 * "fake" clock exactly like the real one.
 */
export async function installFakeTimers(page: Page): Promise<void> {
  await page.clock.install();
  await page.clock.pauseAt(Date.now() + 10_000);
}

/** Runs out the tooltip provider's skip-delay window, so the next hover waits the full delay. */
export async function settleTooltipSkipDelay(page: Page): Promise<void> {
  await page.clock.runFor(TOOLTIP_SKIP_DELAY_MS);
}

/** Runs the clock up to, but not past, the tooltip open delay. */
export async function runToJustBeforeTooltipDelay(page: Page): Promise<void> {
  await page.clock.runFor(TOOLTIP_DELAY_MS - 1);
}

export async function runPastTooltipDelay(page: Page): Promise<void> {
  await page.clock.runFor(1);
}
