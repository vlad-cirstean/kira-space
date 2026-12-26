// Studio dialogs, the stream view and the other Redis key types, for the look compare only. No
// committed picture.
import type { ConnectionSummary } from '@shared/domain/connection';
import { CHANNEL } from '@shared/protocol/events';
import {
  controlSnapshots as sqsControl,
  portSnapshots as sqsPorts,
} from '../../ipc/sqs/sqs.fixture';
import { expect, look, studioTest as test } from '../../ui/fixtures';
import { PREVIEW } from '../../ui/studio/support/datagripFixture';
import { connectionSummary } from '../../ui/studio/support/engineFixture';
import { openQueue } from '../../ui/studio/support/sqsFixture';
import { connectionRow } from '../../ui/studio/support/tree';
import { IPC } from '../../ui/support/ipcChannels';
import { emitWailsEvent } from '../../ui/support/mockRuntime';
import { openRedisKey } from './support/redisKey';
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
  const view = await openQueue(page);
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
    const page = await openRedisKey(relaunch, type as keyof typeof KEYS, rows, 128);
    await look(page, `redis-${type}-key.png`, { picture: false });
  });
}
