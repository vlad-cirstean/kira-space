import { expect, test } from '../ui/fixtures';
import { FIXED_NOW, openPlan } from '../ui/support/adeV2';
import { IPC } from '../ui/support/ipcChannels';

// Usage item baseline: label and value styling with one warn window. Recorded in PR CI.

const HOUR = 3_600_000;

test('the usage readout with a warn window', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    {
      channel: IPC.agentUsageGet,
      response: {
        state: 'ok',
        fiveHour: { usedPercent: 85, resetsAt: FIXED_NOW + 2 * HOUR },
        sevenDay: { usedPercent: 41, resetsAt: FIXED_NOW + 50 * HOUR },
        updatedAt: FIXED_NOW - 5 * 60_000,
      },
    },
  ]);
  const item = page.locator('[data-testid="agent-usage-status"]');
  await expect(item).toHaveText('5h 85% \u00b7 7d 41%');
  await expect(item).toHaveScreenshot('agent-usage.png');
});
