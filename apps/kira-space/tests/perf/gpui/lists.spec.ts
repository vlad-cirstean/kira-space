import { expect, taskFilesWindowTest, studioTest as test } from '../../ui/fixtures';
import { connectAndExpand, connectionCreateArgs } from '../../ui/studio/support/connect';
import { container, openDocker, setupDocker } from '../../ui/studio/support/dockerFixture';
import { openWidgets } from '../../ui/studio/support/mongoFixture';
import {
  APP_CHILDREN,
  APP_PATH,
  connectAndExpandControl,
  postgresConnectionSummary,
} from '../../ui/studio/support/postgresFixture';
import { findRow, treeContainer } from '../../ui/studio/support/tree';
import {
  FILES_BRANCH,
  openFilesWindow,
  taskDirSnaps,
  taskFilesControl,
} from '../../ui/support/adeV2';
import { IPC } from '../../ui/support/ipcChannels';
import { CONTROL, FIXTURE, makeDocs, readSnapshot } from '../studio/documentsFixture';
import { holdScroll, stats, timed, wheeled } from './timing';

const DOCS = 5000;
const CONTAINERS = 400;
const TABLES = 5000;
const SAMPLES = 40;

test('documents list scroll, 5000 documents', async ({ relaunch }) => {
  const docs = makeDocs(DOCS);
  const { window: page } = await relaunch({
    control: CONTROL,
    stream: [
      readSnapshot(100, docs, true),
      readSnapshot(10000, docs, false),
      ...FIXTURE.port.slice(1),
    ],
  });
  await openWidgets(page, 'Mongo Perf');
  await page.click('[data-testid="document-page-size-10000"]');
  const list = page.locator('[data-testid="document-list"] [data-testid="virtual-list"]');
  await expect(page.locator('[data-testid="document-row"]').first()).toBeVisible();
  holdScroll('documents-scroll', await wheeled(list));
});

test('docker container list scroll, 400 containers', async ({ relaunch }) => {
  const grouped = Math.floor(CONTAINERS * 0.4);
  const origins = ['', 'devcontainer', 'testcontainers', 'kind'];
  const list = Array.from({ length: CONTAINERS }, (_, i) => {
    const state = i % 3 === 2 ? 'exited' : 'running';
    const id = `c-${String(i).padStart(4, '0')}`;
    const name = `svc-${String(i).padStart(4, '0')}`;
    if (i < grouped) {
      const project = `proj-${String(Math.floor(i / 5)).padStart(3, '0')}`;
      return container(id, name, state, {
        composeProject: project,
        composeService: `s${i % 5}`,
        origin: 'compose',
        originName: project,
      });
    }
    const origin = origins[i % origins.length] ?? '';
    return container(id, name, state, { origin, originName: origin ? 'x' : '' });
  });
  const { page } = await setupDocker(relaunch, { handlers: { Containers: () => list } });
  await openDocker(page);
  await expect(page.locator('[data-testid="docker-row"]').first()).toBeVisible();
  holdScroll('docker-scroll', await wheeled(page.locator('[data-testid="docker-container-list"]')));
});

test('project tree: cached expand and scroll, 5000 tables', async ({ relaunch }) => {
  const id = 'conn-perf-tree';
  const nodes = [
    ...APP_CHILDREN,
    ...Array.from({ length: TABLES }, (_, i) => ({
      kind: 'table' as const,
      name: `bulk_table_${String(i).padStart(5, '0')}`,
      path: `${APP_PATH}/table:bulk_table_${i}`,
      hasChildren: false,
      detail: `~${i} rows`,
    })),
  ];
  const { window: page } = await relaunch({
    control: [
      { channel: IPC.connectionsList, response: [] },
      {
        channel: IPC.connectionsCreate,
        args: connectionCreateArgs('Perf DB', 'cyan'),
        response: postgresConnectionSummary(id, 'Perf DB', 'cyan'),
      },
      ...connectAndExpandControl(id).map((snap) =>
        snap.channel === IPC.treeChildren && (snap.args as { path?: string })?.path === APP_PATH
          ? { ...snap, response: { nodes, source: 'server', truncated: false } }
          : snap,
      ),
    ],
  });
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
