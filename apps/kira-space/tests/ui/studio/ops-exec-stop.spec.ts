import { expect, test } from '../fixtures';
import { contract } from '../support/contract';
import { IPC } from '../support/ipcChannels';
import { emitEvent } from '../support/mockRuntime';
import type { ControlSnapshot } from '../support/types';

// Contract dbmcp-exec-stop; backend half dbmcpflow TestExecStop. A running exec shows Stop;
// stopping ends the row "Stopped by user".

const SC = 'dbmcp-exec-stop';
const row = (key: string) => {
  const rec = contract<Record<string, unknown>[]>(SC, `OpsService.Recent#${key}`)[0];
  return { ...rec, id: 'op-exec', startedAt: new Date().toISOString() };
};

const CONTROL: ControlSnapshot[] = [
  { channel: IPC.opsRecent, response: [{ ...row('running'), durationMs: null }] },
  { channel: IPC.opsCancel, response: null },
];

test('contract: a running exec row shows its command and a Stop that sends its id', async ({
  relaunch,
}) => {
  const { window, control } = await relaunch({ control: CONTROL });
  await window.click('[data-testid="toggle-operations-panel"]');
  const rows = window.locator('[data-testid="op-row"]');
  await expect(rows).toHaveCount(1);
  await expect(rows.first()).toHaveAttribute('data-status', 'running');
  await expect(rows.first()).toContainText('kubectl logs -f stop-pod');
  await expect(rows.first().locator('[data-testid="op-source-cell"]')).toHaveText('MCP exec');
  await expect(rows.first()).toContainText('Exec');

  await rows.first().click({ button: 'right' });
  await expect(window.getByRole('menuitem', { name: 'Stop' })).toBeEnabled();
  await expect(window.getByRole('menuitem', { name: 'Cancel' })).toHaveCount(0);
  await window.keyboard.press('Escape');

  await window.getByRole('button', { name: 'Stop' }).first().click();
  await expect
    .poll(() => control.log().filter((e) => e.channel === IPC.opsCancel))
    .toEqual([{ channel: IPC.opsCancel, args: { opId: 'op-exec' } }]);
});

test('a press outside the operations panel closes its row menu', async ({ relaunch }) => {
  const { window } = await relaunch({ control: CONTROL });
  await window.click('[data-testid="toggle-operations-panel"]');
  await window.locator('[data-testid="op-row"]').first().click({ button: 'right' });
  const menu = window.locator('[data-testid="context-menu"]');
  await expect(menu).toBeVisible();
  // By position: the menu's backdrop takes the press.
  const tab = await window
    .locator('[data-testid="mode-tab"][data-mode="automations"]')
    .boundingBox();
  if (!tab) throw new Error('the mode tab has no box');
  await window.mouse.click(tab.x + tab.width / 2, tab.y + tab.height / 2);
  await expect(menu).toHaveCount(0);
});

test('contract: the status bar lists the running exec run with Stop', async ({ relaunch }) => {
  const { window, control } = await relaunch({ control: CONTROL });
  await window.locator('[data-testid="status-ops"]').click();
  const item = window.locator('[data-testid="status-ops-row"]');
  await expect(item).toContainText('kubectl');
  await item.locator('[data-testid="status-ops-stop"]').click();
  await expect
    .poll(() => control.log().filter((e) => e.channel === IPC.opsCancel))
    .toEqual([{ channel: IPC.opsCancel, args: { opId: 'op-exec' } }]);
});

test('contract: the stopped row shows Stopped by user and drops Stop', async ({ relaunch }) => {
  const { window } = await relaunch({ control: CONTROL });
  await window.click('[data-testid="toggle-operations-panel"]');
  const rows = window.locator('[data-testid="op-row"]');
  await expect(rows).toHaveCount(1);
  await emitEvent(window, IPC.opUpdate, { ...row('stopped'), durationMs: 1200 });
  await expect(rows.first()).toHaveAttribute('data-status', 'cancelled');
  await expect(rows.first().locator('[data-testid="op-status-note"]')).toHaveText('Stopped');
  await rows.first().click();
  await expect(window.locator('[data-testid="op-detail-error"]')).toHaveText('Stopped by user');
  await expect(window.locator('[data-testid="op-cancel"]')).toHaveCount(0);
});
