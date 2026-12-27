import { codicon, expect, settle, test } from './fixtures';
import { gitOp } from './support/dbOps';
import { IPC } from './support/ipcChannels';
import type { ControlSnapshot } from './support/types';

// Status bar running-ops widget. Backend half: appflow TestOpsLogAndCancel (cancel path and the
// cancellable flag).

function opRecord(overrides: Record<string, unknown>): Record<string, unknown> {
  return gitOp({
    id: 'op-1',
    startedAt: new Date().toISOString(),
    durationMs: null,
    kind: 'push',
    status: 'running',
    command: 'git push',
    subject: 'origin',
    ...overrides,
  });
}

const CONTROL: ControlSnapshot[] = [
  {
    channel: IPC.opsRecent,
    response: [
      opRecord({ id: 'op-push' }),
      opRecord({ id: 'op-merge', kind: 'merge', cancellable: false }),
      opRecord({ id: 'op-bg', kind: 'status', background: true }),
    ],
  },
  { channel: IPC.opsCancel, response: null },
];

test('a cancellable op stops through OpsService.Cancel; a fixed one cannot; background rows are not listed', async ({
  relaunch,
}) => {
  const { window, control } = await relaunch({ control: CONTROL });
  const item = window.locator('[data-testid="status-ops"]');
  await expect(item).toHaveText('2');
  await expect(item).toHaveAttribute('aria-label', '2 operations running');
  await expect(item.locator(`${codicon('run-all')}`)).toHaveCount(1);
  await expect(item.locator('[data-slot="spinner"]')).toHaveCount(0);
  await expect(
    window.locator(`[data-testid="mode-tab"][data-mode="automations"] ${codicon('run-all')}`),
  ).toHaveCount(1);
  await item.click();
  const rows = window.locator('[data-testid="status-ops-row"]');
  await expect(rows).toHaveCount(2);
  await expect(window.locator('[data-op-id="op-bg"]')).toHaveCount(0);

  await expect(
    rows.filter({ hasText: 'merge' }).locator('[data-testid="status-ops-stop"]'),
  ).toBeDisabled();
  await rows.filter({ hasText: 'push' }).locator('[data-testid="status-ops-stop"]').click();
  await expect
    .poll(() => control.log().filter((e) => e.channel === IPC.opsCancel))
    .toEqual([{ channel: IPC.opsCancel, args: { opId: 'op-push' } }]);
});

test('a second click on the running count closes its popover', async ({ relaunch }) => {
  const { window } = await relaunch({ control: CONTROL });
  const item = window.locator('[data-testid="status-ops"]');
  await item.click();
  await expect(window.locator('[data-testid="status-ops-popover"]')).toBeVisible();
  await item.click();
  await settle(window, 'a reopen would draw in the next frame');
  await expect(window.locator('[data-testid="status-ops-popover"]')).toHaveCount(0);
});

test('a press outside the running popover closes it and reaches what is under', async ({
  relaunch,
}) => {
  const { window } = await relaunch({ control: CONTROL });
  await window.locator('[data-testid="status-ops"]').click();
  await expect(window.locator('[data-testid="status-ops-popover"]')).toBeVisible();
  const tab = window.locator('[data-testid="mode-tab"][data-mode="automations"]');
  await tab.click();
  await expect(window.locator('[data-testid="status-ops-popover"]')).toHaveCount(0);
  await expect(tab).toHaveAttribute('aria-pressed', 'true');
});

for (const button of ['right', 'middle'] as const) {
  test(`a ${button} press outside the running popover closes it`, async ({ relaunch }) => {
    const { window } = await relaunch({ control: CONTROL });
    await window.locator('[data-testid="status-ops"]').click();
    await expect(window.locator('[data-testid="status-ops-popover"]')).toBeVisible();
    await window.locator('[data-testid="mode-tab"][data-mode="automations"]').click({ button });
    await expect(window.locator('[data-testid="status-ops-popover"]')).toHaveCount(0);
  });
}
