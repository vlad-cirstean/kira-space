import type { ConnectionSummary } from '@shared/domain/connection';
import type { UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import type { ControlSnapshot } from '../../../ipc/support/types';
import { IPC } from '../../support/ipcChannels';
import { connectFirst } from './connect';
import { connectionSummary } from './engineFixture';
import { expandRow, findRow } from './tree';

// Real capture of a Redis 7 container's connect() response, not hand-written.

const SERVER_VERSION = 'Redis 7.4.11';

const CAPS = {
  tabular: false,
  documents: false,
  keyValue: true,
  stream: false,
  keyBrowser: true,
  keyTypes: true,
  defaultPageKind: 'keyvalue' as const,
  sql: true,
  definition: false,
  describe: false,
  projection: false,
  serverFilter: false,
  exactCount: true,
  pagination: 'cursor' as const,
  foreignKeys: false,
  canInsert: true,
  canUpdate: true,
  canDelete: true,
  writable: true,
  transactions: false,
  cancel: true,
  fileTransfer: false,
};

export function connectControl(connectionId: string): ControlSnapshot[] {
  return [
    {
      channel: IPC.connectionsConnect,
      args: { id: connectionId },
      response: {
        connectionId,
        status: 'connected',
        serverVersion: SERVER_VERSION,
        error: null,
        since: 1735689600000,
        caps: CAPS,
      },
    },
  ];
}

export function redisConnectionSummary(
  id: string,
  name: string,
  color: ConnectionSummary['color'],
): ConnectionSummary {
  return connectionSummary('redis', 6379, '0', null, id, name, color);
}

export const REDIS_DB0 = 'database:db0';

export async function openRedisBrowse(page: UiPage): Promise<void> {
  await connectFirst(page);
  await expandRow(page, '');
  await (await findRow(page, REDIS_DB0)).dblclick();
  await expect(page.locator('[data-testid="browse-view"]')).toHaveAttribute(
    'data-level',
    REDIS_DB0,
  );
}
