import {
  controlSnapshots as redisControl,
  portSnapshots as redisPorts,
} from '../../ipc/redis/redis.fixture';
import { expect, look, studioTest as test } from '../../ui/fixtures';
import { openRedisBrowse, REDIS_DB0 } from '../../ui/studio/support/redisFixture';
import {
  BUCKET_PATH,
  OBJECT_PATH,
  openS3Browse,
  s3Control,
} from '../../ui/studio/support/s3Fixture';
import { settleFonts } from './support/settle';

const USER_NS = `${REDIS_DB0}/namespace:user`;
const USER1_NS = `${USER_NS}/namespace:1`;
const BIGHASH = `${USER1_NS}/key:user%3A1%3Abighash`;

test('redis browse with a key open', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: redisControl, stream: redisPorts });
  await openRedisBrowse(page);
  const row = (path: string) => page.locator(`[data-testid="browse-row"][data-path="${path}"]`);
  await row(USER_NS).dblclick();
  await row(USER1_NS).dblclick();
  await row(BIGHASH).dblclick();
  await expect(
    page.locator('[data-testid="browse-detail-pane"] [data-testid="keyvalue-pane"]'),
  ).toBeVisible();

  await settleFonts(page);
  await look(page, 'browse-redis-key.png', { picture: false });
});

test('s3 browse with an object open', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: s3Control });
  await openS3Browse(page);
  await page.locator(`[data-testid="browse-row"][data-path="${OBJECT_PATH}"]`).dblclick();
  await expect(page.locator('[data-testid="browse-view"]')).toHaveAttribute(
    'data-level',
    BUCKET_PATH,
  );
  await expect(
    page.locator('[data-testid="browse-detail-pane"] [data-testid="keyvalue-pane"]'),
  ).toBeVisible();

  await settleFonts(page);
  await look(page, 'browse-s3-object.png', { picture: false });
});
