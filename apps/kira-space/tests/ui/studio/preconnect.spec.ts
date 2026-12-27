import type { ConnectionSummary } from '@shared/domain/connection';
import type { ControlSnapshot } from '../../ipc/support/types';
import { expect, part, studioTest as test } from '../fixtures';
import { IPC } from '../support/ipcChannels';
import { openConnectionTab } from './support/connectionForm';
import { connectionSummary } from './support/engineFixture';
import { connectionRow } from './support/tree';

// Ported from tests/e2e/preconnect.spec.ts. `preconnect` and `preconnect_delay_sec` are file
// fields, checked by connfiles and dbflow.

const FAILING: ConnectionSummary = {
  ...connectionSummary(
    'postgres',
    1,
    'testdb',
    'testuser',
    'conn-preconnect',
    'Preconnect Test',
    'none',
  ),
  file: 'preconnect-test.yaml',
  preconnect: 'echo nope >&2; exit 3',
};

const CONTROL: ControlSnapshot[] = [
  { channel: IPC.connectionsList, response: [FAILING] },
  {
    channel: IPC.connectionsConnect,
    args: { id: FAILING.id },
    response: {
      connectionId: FAILING.id,
      status: 'error',
      serverVersion: null,
      error: 'Pre-connect script exited (echo nope >&2; exit 3): exit 3\nnope',
      since: 1735689600000,
      caps: null,
    },
  },
];

test('preconnect — a failing script aborts the connect before the adapter is contacted', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: CONTROL });

  const failRow = await connectionRow(page, 'Preconnect Test');
  await failRow.click({ button: 'right' });
  await page.click('[data-testid="menu-item-connect"]');
  await expect(failRow.locator(part('status-dot'))).toHaveAttribute('data-status', 'error', {
    timeout: 10_000,
  });
  await failRow.locator(part('status-dot')).hover();
  const statusTooltip = page.locator('[data-slot="tooltip-content"]').first();
  await expect(statusTooltip).toContainText(/exit 3/);
  await expect(statusTooltip).toContainText(/nope/);
});

test('a pre-connect delay out of range shows the range error', async ({ relaunch }) => {
  const preconnect = { command: 'true', delay_sec: 301 };
  const text = 'name: Pg\nkind: postgres\npreconnect:\n  command: "true"\n  delay_sec: 301\n';
  const value = { name: 'Pg', kind: 'postgres', preconnect };
  const { page } = await openConnectionTab(relaunch, { text, value }, 'preconnect');
  await expect(page.locator('[data-testid="connection-preconnect-delay-error"]')).toContainText(
    'Whole seconds, 0–300',
  );
});
