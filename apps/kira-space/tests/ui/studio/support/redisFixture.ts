import type { Page } from '@playwright/test';
import type { ConnectionSummary } from '@shared/domain/connection';
import type { ControlSnapshot } from '../../../ipc/support/types';
import { expect } from '../../fixtures';
import { IPC } from '../../support/ipcChannels';
import { connectionRow, expandRow, findRow, openRowMenu } from './tree';

// Real capture of a Redis 7 container's connect() response via `bun scripts/capture-tree.ts redis --recipe-file ...`, not
// hand-written. Unlike Postgres (CLAUDE.md's Docker section), the Redis container starts and the capture completes under plain
// `bun run`.
//
// Nothing beyond `connect` is needed: autocomplete.spec.ts's two Redis scenarios (command-name completion, lint diagnostics)
// exercise `console/completion.ts`'s `redisCompletionSource()` and `console/lint.ts`'s redis tokenizer, pure client-side
// vocabulary/grammar with no backend round trip (see apps/kira-space/frontend/src/studio/views/console/completion.ts's
// `REDIS_COMMANDS`, a curated constant, not fetched), and neither expands the tree (both open the console from the connection
// root).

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
  return {
    file: 'fixture.yaml',
    id,
    name,
    kind: 'redis',
    color,
    mode: 'fields',
    readOnly: false,
    host: '127.0.0.1',
    port: 6379,
    database: '0',
    username: null,
    uri: null,
    options: {},
    preconnect: null,
    preconnectSidecar: false,
    preconnectDelaySec: 0,
    autoExplain: false,
    throttlePerSec: 0,
    explainThresholdRows: 0,
    mcpEnabled: false,
    mcpDescription: '',
    mcpReadMode: 'allow',
    mcpWriteMode: 'prompt',
    mcpDdlMode: 'deny',
    mcpAutoExplain: true,
    mcpReview: { read: 'inherit', write: 'inherit', ddl: 'inherit', masked: 'inherit' },
    mcpMaskedMode: 'inherit',
    mcpStatementTimeoutSec: 10,
    mcpTables: null,
    maskReviewOn: false,
    sortOrder: 0,
    createdAt: '2026-01-01T00:00:00.000Z',
    updatedAt: '2026-01-01T00:00:00.000Z',
  };
}

export const REDIS_DB0 = 'database:db0';

export async function openRedisBrowse(page: Page): Promise<void> {
  await openRowMenu(page, '');
  await page.click('[data-testid="menu-item-connect"]');
  await expect(connectionRow(page).locator('.status-dot')).toHaveAttribute(
    'data-status',
    'connected',
    { timeout: 10_000 },
  );
  await expandRow(page, '');
  await (await findRow(page, REDIS_DB0)).dblclick();
  await expect(page.locator('[data-testid="browse-view"]')).toHaveAttribute(
    'data-level',
    REDIS_DB0,
  );
}
