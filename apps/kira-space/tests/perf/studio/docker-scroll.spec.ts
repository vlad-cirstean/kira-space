import {
  attachResults,
  FLICK_LADDER,
  type FlickResult,
  measureFlick,
  RssSampler,
} from '@workbench/testing/ui/perfProbe';
import { studioTest as test } from '../../ui/fixtures';
import { openDocker, setupDocker } from '../../ui/studio/support/dockerFixture';
import { containerList } from '../support/dockerList';

// Docker container list: NCONTAINERS (default 400), compose groups of 5 for the first 40%.

const NCONTAINERS = Number(process.env.NCONTAINERS ?? 400);
const list = containerList(NCONTAINERS);

test('perf: docker container list', async ({ relaunch }, info) => {
  test.setTimeout(180_000);
  const { page } = await setupDocker(relaunch, { handlers: { Containers: () => list } });
  await openDocker(page);
  const box = await page.locator('[data-testid="docker-container-list"]').boundingBox();
  if (!box) throw new Error('container list has no box');
  await page.mouse.move(box.x + 60, box.y + 200);
  const mounted = await page
    .locator('[data-testid="docker-row"], [data-testid="docker-group"]')
    .count();
  console.log(`PERF docker rows mounted: ${mounted}`);

  const rss = new RssSampler();
  rss.start();
  const results: FlickResult[] = [];
  for (const { label, opts } of FLICK_LADDER) {
    results.push(await measureFlick(page, rss, label, opts));
  }
  rss.stop();
  await attachResults(info, results);
});
