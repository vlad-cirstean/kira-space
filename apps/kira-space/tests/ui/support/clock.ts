import type { Page } from '@playwright/test';
import { AUTO_REFRESH_COALESCE_MS } from '../../../../../packages/git-ui/src/state/refreshTiming';
import {
  TOOLTIP_DELAY_MS,
  TOOLTIP_SKIP_DELAY_MS,
} from '../../../../../packages/theme/src/components/ui/tooltip/timing';

/**
 * Installs the fake clock after boot, then freezes it: app timers fire only when advanced; the git
 * transport keeps real timers.
 */
export async function freezeClock(page: Page): Promise<void> {
  await page.clock.install();
  await page.clock.pauseAt(Date.now() + 10_000);
}

/** Runs out the auto-refresh coalesce window. */
export async function runCoalesceWindow(page: Page): Promise<void> {
  await page.clock.runFor(AUTO_REFRESH_COALESCE_MS);
}

/**
 * Installs Playwright's fake clock, paused: without `pauseAt`, CDP round trips keep advancing real
 * time.
 */
export async function installFakeTimers(page: Page): Promise<void> {
  await page.clock.install();
  await page.clock.pauseAt(Date.now() + 10_000);
}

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
