import type { Page } from '@playwright/test';
import { expect } from '@playwright/test';
import { test } from '../ui/fixtures';
import { FIXED_NOW, openPlan } from '../ui/support/adeV2';
import { IPC } from '../ui/support/ipcChannels';

// Usage widget baselines: item, left status group and tooltip. Recorded in PR CI.

const HOUR = 3_600_000;

function usage(five: number, seven: number) {
  return [
    {
      channel: IPC.agentUsageGet,
      response: {
        state: 'ok',
        fiveHour: { usedPercent: five, resetsAt: FIXED_NOW + 2 * HOUR },
        sevenDay: { usedPercent: seven, resetsAt: FIXED_NOW + 50 * HOUR },
        updatedAt: FIXED_NOW - 5 * 60_000,
      },
    },
  ];
}

const itemOf = (page: Page) => page.locator('[data-testid="agent-usage-status"]');

test('the usage readout with a warn window', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, usage(85, 41));
  await expect(page.locator('[data-testid="agent-usage-window"]')).toHaveText(['5h 85%', '7d 41%']);
  await expect(itemOf(page)).toHaveScreenshot('agent-usage.png');
  await expect(page.locator('[data-testid="status-bar-left"]')).toHaveScreenshot(
    'agent-usage-left.png',
  );
});

test('the usage tooltip near the limit', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, usage(97, 88));
  await itemOf(page).hover();
  const tip = page.locator('[data-testid="agent-usage-tooltip"]');
  await expect(tip).toBeVisible();
  await expect(tip).toHaveScreenshot('agent-usage-tip.png');
});
