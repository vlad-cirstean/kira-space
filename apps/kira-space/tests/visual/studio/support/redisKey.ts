import { controlSnapshots } from '../../../ipc/redis/redis.fixture';
import { expect, type studioTest } from '../../../ui/fixtures';
import { readSnapshot } from '../../../ui/studio/support/engineFixture';
import { openRedisBrowse, REDIS_DB0 } from '../../../ui/studio/support/redisFixture';
import { openBrowseLeaf } from '../../../ui/studio/support/tree';
import { settleFonts } from './settle';

type Relaunch = Parameters<Parameters<typeof studioTest>[2]>[0]['relaunch'];

/** Opens the fixture's session key, read as `redisType` with `rows`, and waits for its table. */
export async function openRedisKey(
  relaunch: Relaunch,
  redisType: 'string' | 'list' | 'zset' | 'stream',
  rows: { fields: readonly string[]; values: readonly string[] },
  memoryBytes: number,
) {
  const ns = `${REDIS_DB0}/namespace:session`;
  const path = `${ns}/key:session%3Aabc`;
  const read = readSnapshot('test-redis', path, {
    kind: 'keyvalue',
    redisType,
    ttlMs: 9_999_000,
    memoryBytes,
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
  const { window: page } = await relaunch({ control: controlSnapshots, stream: [read, read] });
  await openRedisBrowse(page);
  await page.locator(`[data-testid="browse-row"][data-path="${ns}"]`).dblclick();
  await openBrowseLeaf(page, path);
  await expect(page.locator('[data-testid="keyvalue-row"]').first()).toBeVisible();
  await settleFonts(page);
  return page;
}
