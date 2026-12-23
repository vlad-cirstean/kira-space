import type { ApprovalItem } from '@shared/domain/approvals';
import type { ConnectionSummary } from '@shared/domain/connection';
import { CHANNEL } from '@shared/protocol/events';
import { expect } from '@workbench/testing/ui/driver/expect';
import { part } from '@workbench/testing/ui/driver/parts';
import type { ControlSnapshot } from '../../ipc/support/types';
import { studioTest as test } from '../fixtures';
import { contract } from '../support/contract';
import { IPC } from '../support/ipcChannels';
import { emitWailsEvent } from '../support/mockRuntime';
import { connectionSummary } from './support/engineFixture';
import { connectionRow } from './support/tree';

// Contract dbmcp-unreachable; backend half: dbmcpflow TestDbMcpUnreachableRaisesNoApproval.

const SCENARIO = 'dbmcp-unreachable';
const ID = 'conn-unreachable';

const CONNECTION: ConnectionSummary = {
  ...connectionSummary('sqlite', null, '/data/mcp.db', null, ID, 'Unreachable Test', 'none'),
  file: 'unreachable-test.yaml',
  host: null,
  mcpEnabled: true,
};

const CONTROL: ControlSnapshot[] = [
  { channel: IPC.connectionsList, response: [CONNECTION] },
  {
    channel: IPC.approvalsList,
    response: contract<ApprovalItem[]>(SCENARIO, 'ApprovalsService.List'),
  },
];

test('dbmcp unreachable — the row shows the lost connection and no approval is queued', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: CONTROL });
  const row = await connectionRow(page, CONNECTION.name);

  const lost = contract<Record<string, unknown>>(SCENARIO, 'event:kira:connection:state#lost');
  await emitWailsEvent(page, CHANNEL.connectionState, { ...lost, connectionId: ID });

  await expect(row.locator(part('status-dot'))).toHaveAttribute('data-status', 'error', {
    timeout: 10_000,
  });
  await row.locator(part('status-dot')).hover();
  await expect(page.locator('[data-slot="tooltip-content"]').first()).toContainText(
    /Connection lost/,
  );
  await expect(page.locator('[data-testid="approvals-dialog"]')).toHaveCount(0);
  await expect(page.locator('[data-testid="approvals-toast"]')).toHaveCount(0);
});
