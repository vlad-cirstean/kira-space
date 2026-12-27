import { expect, taskFilesWindowTest, studioTest as test } from '../../ui/fixtures';
import { connectAndExpand } from '../../ui/studio/support/connect';
import { openDocker, setupDocker } from '../../ui/studio/support/dockerFixture';
import { openWidgets } from '../../ui/studio/support/mongoFixture';
import { APP_PATH } from '../../ui/studio/support/postgresFixture';
import { findRow, treeContainer } from '../../ui/studio/support/tree';
import {
  FILES_BRANCH,
  openFilesWindow,
  taskDirSnaps,
  taskFilesControl,
} from '../../ui/support/adeV2';
import { CONTROL, makeDocs, pagedDocsStream } from '../studio/documentsFixture';
import { containerList } from '../support/dockerList';
import { largeSchemaControl } from '../support/largeSchema';
import { holdScroll, stats, timed, wheeled } from './timing';

const DOCS = 5000;
const CONTAINERS = 400;
const TABLES = 5000;
const SAMPLES = 40;

test('documents list scroll, 5000 documents', async ({ relaunch }) => {
  const docs = makeDocs(DOCS);
  const { window: page } = await relaunch({
    control: CONTROL,
    stream: pagedDocsStream(docs),
  });
  await openWidgets(page, 'Mongo Perf');
  await page.click('[data-testid="document-page-size-10000"]');
  const list = page.locator('[data-testid="document-list"] [data-testid="virtual-list"]');
  await expect(page.locator('[data-testid="document-row"]').first()).toBeVisible();
  holdScroll('documents-scroll', await wheeled(list));
});

test('docker container list scroll, 400 containers', async ({ relaunch }) => {
  const list = containerList(CONTAINERS);
  const { page } = await setupDocker(relaunch, { handlers: { Containers: () => list } });
  await openDocker(page);
  await expect(page.locator('[data-testid="docker-row"]').first()).toBeVisible();
  holdScroll('docker-scroll', await wheeled(page.locator('[data-testid="docker-container-list"]')));
});

test('project tree: cached expand and scroll, 5000 tables', async ({ relaunch }) => {
  const id = 'conn-perf-tree';
  const { window: page } = await relaunch({ control: largeSchemaControl(id, TABLES) });
  await connectAndExpand(page, 'Perf DB', 'cyan');
  const schema = await findRow(page, APP_PATH);
  const box = await schema.locator('[data-testid="tree-twisty"]').boundingBox();
  if (!box) throw new Error('no twisty');
  const x = box.x + box.width / 2;
  const y = box.y + box.height / 2;
  const child = page.locator(
    `[data-testid="tree-row"][data-path="${APP_PATH}/table:bulk_table_0"]`,
  );
  await expect(child).toHaveCount(1);
  const expand: number[] = [];
  for (let i = 0; i < SAMPLES; i++) {
    await page.mouse.click(x, y);
    await expect(child).toHaveCount(0);
    expand.push(await timed(() => page.mouse.click(x, y)));
    expect(await child.count()).toBe(1);
  }
  expect.soft(stats('tree-expand-5000', expand).p95).toBeLessThanOrEqual(50);
  holdScroll('tree-scroll', await wheeled(treeContainer(page)));
});

// The web probe's recorded expand times are the ceilings.
for (const [entries, ceiling] of [
  [5000, 139],
  [50000, 244],
] as const) {
  taskFilesWindowTest(`ade file tree, ${entries} entries`, async ({ relaunch }) => {
    const names = Array.from({ length: entries }, (_, i) => `file${String(i).padStart(5, '0')}.ts`);
    const { window: page } = await openFilesWindow(
      relaunch,
      taskFilesControl([...taskDirSnaps(FILES_BRANCH, { '': ['big/'], big: names })]),
    );
    const big = page.locator('[data-testid="ade-files-row"][data-path="big"]');
    await expect(big).toBeVisible();
    const first = page.locator('[data-testid="ade-files-row"][data-path="big/file00000.ts"]');
    const expandMs = await timed(async () => {
      await big.click();
      await expect(first).toHaveCount(1);
    });
    expect.soft(stats(`ade-files-expand-${entries}`, [expandMs]).max).toBeLessThanOrEqual(ceiling);
    holdScroll(
      `ade-files-scroll-${entries}`,
      await wheeled(page.locator('[data-testid="ade-files-tree"] [role="tree"]')),
    );
  });
}
