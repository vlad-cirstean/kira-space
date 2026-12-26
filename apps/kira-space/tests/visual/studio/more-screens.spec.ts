// Studio dialogs, the stream view and the other Redis key types, for the look compare only. No
// committed picture.
import type { ConnectionSummary } from '@shared/domain/connection';
import type { DataGripPreview } from '@shared/domain/datagrip';
import { CHANNEL } from '@shared/protocol/events';
import { controlSnapshots as redisControl } from '../../ipc/redis/redis.fixture';
import {
  controlSnapshots as sqsControl,
  portSnapshots as sqsPorts,
} from '../../ipc/sqs/sqs.fixture';
import { expect, look, studioTest as test } from '../../ui/fixtures';
import { connectFirst } from '../../ui/studio/support/connect';
import { connectionSummary, readSnapshot } from '../../ui/studio/support/engineFixture';
import { openRedisBrowse, REDIS_DB0 } from '../../ui/studio/support/redisFixture';
import { SQS_QUEUE_PATH } from '../../ui/studio/support/sqsFixture';
import { connectionRow, expandRow, findRow, openBrowseLeaf } from '../../ui/studio/support/tree';
import { IPC } from '../../ui/support/ipcChannels';
import { emitWailsEvent } from '../../ui/support/mockRuntime';
import { settleFonts } from './support/settle';

const PG: ConnectionSummary = {
  ...connectionSummary('postgres', 5432, 'testdb', 'testuser', 'c-pg', 'Fields PG', 'blue'),
  mode: 'fields',
  sortOrder: 0,
};

test('update credentials dialog with a pasted block', async ({ relaunch }) => {
  const { window: page } = await relaunch({
    control: [{ channel: IPC.connectionsList, response: [PG] }],
  });
  await connectionRow(page, PG.name).click({ button: 'right' });
  await page.click('[data-testid="menu-item-update-credentials"]');
  await page.fill(
    '[data-testid="paste-credentials-input"]',
    'PGHOST=elsewhere\nPGUSER=rotated\nPGPASSWORD=example',
  );
  await expect(page.locator('[data-testid="paste-credentials-also-found"]')).toContainText('host');
  await settleFonts(page);
  await look(
    page.locator('[data-testid="credentials-update-dialog"]'),
    'credentials-update-dialog.png',
    { picture: false },
  );
});

const PREVIEW: DataGripPreview = {
  projectDir: '/home/u/orders-service',
  rows: [
    {
      uuid: 'uuid-pg',
      name: 'pg-main',
      importable: true,
      kind: 'postgres',
      host: 'pg.example.internal',
      port: 5432,
      database: 'appdb',
      username: 'app',
      passwordOutlook: 'will-attempt',
      warnings: [],
    },
    {
      uuid: 'uuid-oracle',
      name: 'legacy-oracle',
      importable: false,
      skipReason: 'unsupported-engine',
      skipDetail: 'oracle',
      warnings: [],
    },
    {
      uuid: 'uuid-not-saved',
      name: 'ci-db',
      importable: true,
      kind: 'mysql',
      host: 'ci.example.internal',
      port: 3306,
      database: 'ci',
      username: 'ci',
      passwordOutlook: 'not-saved',
      warnings: [],
    },
  ],
};

test('datagrip import preview', async ({ relaunch }) => {
  const { window: page } = await relaunch({
    control: [
      { channel: IPC.filesChooseFolder, response: { canceled: false, path: PREVIEW.projectDir } },
      { channel: IPC.datagripScan, response: PREVIEW },
    ],
  });
  await emitWailsEvent(page, CHANNEL.importDataGrip, undefined);
  await expect(page.locator('[data-testid="datagrip-row-uuid-pg"]')).toBeVisible();
  await settleFonts(page);
  await look(page.locator('[data-testid="datagrip-import-dialog"]'), 'datagrip-import-dialog.png', {
    picture: false,
  });
});

test('sqs stream view after a poll', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: sqsControl, stream: sqsPorts });
  await connectFirst(page);
  await expandRow(page, '');
  await (await findRow(page, SQS_QUEUE_PATH)).dblclick();
  const view = page.locator(`[data-testid="stream-view"][data-path="${SQS_QUEUE_PATH}"]`);
  await view.locator('[data-testid="stream-poll"]').click();
  await expect(view.locator('[data-testid="stream-row"]').first()).toBeVisible();
  await settleFonts(page);
  await look(page, 'sqs-stream-view.png', { picture: false });
});

const KEYS = {
  list: { fields: ['0', '1', '2'], values: ['first', 'second', 'third'] },
  zset: { fields: ['alice', 'bob'], values: ['1.5', '2'] },
  stream: {
    fields: ['1735689600000-0', '1735689600001-0'],
    values: ['{"event":"login"}', '{"event":"logout"}'],
  },
} as const;

for (const [type, rows] of Object.entries(KEYS)) {
  test(`redis ${type} key`, async ({ relaunch }) => {
    const ns = `${REDIS_DB0}/namespace:session`;
    const path = `${ns}/key:session%3Aabc`;
    const read = readSnapshot('test-redis', path, {
      kind: 'keyvalue',
      redisType: type as keyof typeof KEYS,
      ttlMs: 9_999_000,
      memoryBytes: 128,
      fields: [...rows.fields],
      values: [...rows.values],
      position: {
        offset: 0,
        pageSize: rows.fields.length,
        hasMore: false,
        nextToken: null,
        prevToken: null,
        strategy: 'offset',
      },
    });
    const { window: page } = await relaunch({ control: redisControl, stream: [read, read] });
    await openRedisBrowse(page);
    await page.locator(`[data-testid="browse-row"][data-path="${ns}"]`).dblclick();
    await openBrowseLeaf(page, path);
    await expect(page.locator('[data-testid="keyvalue-row"]').first()).toBeVisible();
    await settleFonts(page);
    await look(page, `redis-${type}-key.png`, { picture: false });
  });
}
