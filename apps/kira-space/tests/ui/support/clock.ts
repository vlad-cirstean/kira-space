import type { UiPage } from '@workbench/testing/ui/driver/api';
import { AUTO_REFRESH_COALESCE_MS } from '../../../../../packages/git-ui/src/state/refreshTiming';
import {
  TOOLTIP_DELAY_MS,
  TOOLTIP_SKIP_DELAY_MS,
} from '../../../../../packages/theme/src/components/ui/tooltip/timing';

/**
 * Installs the fake clock after boot, then freezes it: app timers fire only when advanced; the git
 * transport keeps real timers.
 */
export async function freezeClock(page: UiPage): Promise<void> {
  await page.clock.install();
  await page.clock.pauseAt(Date.now() + 10_000);
}

/** Runs out the auto-refresh coalesce window. */
export async function runCoalesceWindow(page: UiPage): Promise<void> {
  await page.clock.runFor(AUTO_REFRESH_COALESCE_MS);
}

/**
 * Installs Playwright's fake clock, paused: without `pauseAt`, CDP round trips keep advancing real
 * time.
 */
export async function installFakeTimers(page: UiPage): Promise<void> {
  await page.clock.install();
  await page.clock.pauseAt(Date.now() + 10_000);
}

export async function settleTooltipSkipDelay(page: UiPage): Promise<void> {
  await page.clock.runFor(TOOLTIP_SKIP_DELAY_MS);
}

/** Runs the clock up to, but not past, the tooltip open delay. */
export async function runToJustBeforeTooltipDelay(page: UiPage): Promise<void> {
  await page.clock.runFor(TOOLTIP_DELAY_MS - 1);
}

export async function runPastTooltipDelay(page: UiPage): Promise<void> {
  await page.clock.runFor(1);
}
