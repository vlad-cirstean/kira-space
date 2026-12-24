import { expect, part, scroll, test, type UiPage, webEvalAll } from './fixtures';
import { openPortGraph, PORT_REPO, type Relaunch } from './support/gitUiPortFixtures';
import {
  buildForkInterleaveChunk,
  buildForkInterleaveRefsList,
  buildGraphStreamChunk,
  buildMultiBranchChunk,
  buildMultiBranchRefsList,
  FORK_INTERLEAVE_DISPLAY_SUBJECTS,
} from './support/graphStreamFixture';

// Date-ordered layout over the multi-branch fixture: main (3 commits), feature-newer (5,
// collapsed), feature-older (2).

const grid = '[data-testid="commit-grid"]';

async function bootBranchOrder(relaunch: Relaunch): Promise<UiPage> {
  const page = await openPortGraph(relaunch, {
    chunks: [buildGraphStreamChunk(PORT_REPO.repoId, 0, buildMultiBranchChunk())],
    results: { 'refs.list': buildMultiBranchRefsList() },
  });
  await expect(page.locator(`${grid} ${part('grid-row')}[data-row="6"]`)).toBeVisible();
  return page;
}

const messageCell = (p: UiPage, row: number) =>
  p.locator(`${grid} ${part('grid-row')}[data-row="${row}"] ${part('grid-cell-message')}`).first();

const rowPaths = (p: UiPage, row: number) =>
  p.locator(
    `${grid} ${part('grid-row')}[data-row="${row}"] [data-testid="graph-svg"] ${part('graph-edge')}`,
  );

const pathCount = (p: UiPage, row: number) => rowPaths(p, row).count();

/** Every edge is drawn solid. The solid count fails when edges carry no dash state at all. */
async function expectSolidEdges(p: UiPage): Promise<void> {
  const edges = p.locator(`${grid} ${part('graph-edge')}`);
  await expect(edges.first()).toBeAttached();
  await expect(p.locator(`${grid} ${part('graph-edge-solid')}`)).toHaveCount(await edges.count());
  await expect(p.locator(`${grid} ${part('graph-edge-dashed')}`)).toHaveCount(0);
}

test('no dashed fork stubs; the placeholder and G1 connect by lane down to M1 and M2', async ({
  relaunch,
}) => {
  const page = await bootBranchOrder(relaunch);

  await expectSolidEdges(page);
  await expect(messageCell(page, 5)).toContainText('main M1');
  await expect(messageCell(page, 3)).toContainText('feature-older oldest (G1)');
  await expect(messageCell(page, 6)).toContainText('main root (M2)');
  // The placeholder's lane runs to M1 and G1 runs to M2.
  for (const row of [2, 3, 4]) {
    expect(await pathCount(page, row)).toBeGreaterThanOrEqual(2);
  }
  expect(await pathCount(page, 5)).toBeGreaterThanOrEqual(2);
});

test('a collapsed run shows its tip then the placeholder, never its oldest commit', async ({
  relaunch,
}) => {
  const page = await bootBranchOrder(relaunch);

  await expect(messageCell(page, 0)).toContainText('feature-newer tip (F0)');
  // The web puts the test id on the message cell, GPUI on the mark inside it.
  await expect(
    page.locator(`${grid} ${part('grid-row')}[data-row="1"] [data-testid="graph-collapsed-row"]`),
  ).toHaveCount(1);
  await expect(messageCell(page, 1)).toContainText('4 more commits on feature-newer');
  await expect(messageCell(page, 2)).toContainText('feature-older tip (G0)');
  await expect(page.locator(grid).getByText('feature-newer oldest (F4)')).toHaveCount(0);
});

test('expanding a collapsed group lists its members in order', async ({ relaunch }) => {
  const page = await bootBranchOrder(relaunch);
  await messageCell(page, 1).click();

  await expect(page.locator(`${grid} ${part('grid-row')}[data-row="9"]`)).toBeVisible();
  await expect(page.locator('[data-testid="graph-collapsed-row"]')).toHaveCount(0);
  const expected = [
    'feature-newer tip (F0)',
    'feature-newer F1',
    'feature-newer F2',
    'feature-newer F3',
    'feature-newer oldest (F4)',
    'feature-older tip (G0)',
    'feature-older oldest (G1)',
  ];
  for (const [i, text] of expected.entries()) {
    await expect(messageCell(page, i)).toContainText(text);
  }
});

test('collapse toggled off lists every row in store order and never overlaps rows', async ({
  relaunch,
}) => {
  const page = await bootBranchOrder(relaunch);
  await page.locator('[data-testid="graph-collapse-toggle"]').click();
  await expect(page.locator(`${grid} ${part('grid-row')}[data-row="9"]`)).toBeVisible();

  await expect(messageCell(page, 0)).toContainText('feature-newer tip (F0)');
  await expect(messageCell(page, 4)).toContainText('feature-newer oldest (F4)');
  await expect(messageCell(page, 5)).toContainText('feature-older tip (G0)');
  await expect(messageCell(page, 7)).toContainText('main tip (M0)');
  await expectSolidEdges(page);

  // The first viewport is the left pane's.
  const viewport = await scroll(
    page.locator(`${grid} ${part('grid-viewport-top')}`).first(),
  ).read();
  expect(viewport.width - viewport.clientWidth).toBeLessThanOrEqual(0);

  const rows = await Promise.all(
    (await page.locator(`${grid} ${part('grid-row')}`).all()).map(async (el) => {
      const box = await el.boundingBox();
      if (!box) throw new Error('row has no box');
      const row = Number(await el.getAttribute('data-row'));
      return { row, top: box.y, bottom: box.y + box.height };
    }),
  );
  rows.sort((a, b) => a.row - b.row);
  expect(rows.length).toBeGreaterThanOrEqual(10);
  for (let i = 1; i < rows.length; i++) {
    expect(rows[i].top).toBeGreaterThanOrEqual(rows[i - 1].bottom - 1);
  }
});

test('sibling branches that interleave render contiguously, each with a real edge to the fork', {
  tag: '@web',
}, async ({ relaunch }) => {
  const page = await openPortGraph(relaunch, {
    chunks: [buildGraphStreamChunk(PORT_REPO.repoId, 0, buildForkInterleaveChunk())],
    results: { 'refs.list': buildForkInterleaveRefsList() },
  });
  await page.locator('[data-testid="graph-collapse-toggle"]').click();
  await expect(page.locator(`${grid} ${part('grid-row')}[data-row="11"]`)).toBeVisible();

  for (const [row, subject] of FORK_INTERLEAVE_DISPLAY_SUBJECTS.entries()) {
    await expect(messageCell(page, row)).toContainText(new RegExp(`\\b${subject}\\b`));
  }
  await expectSolidEdges(page);

  for (const [tipRow, lastRow] of [
    [7, 10],
    [9, 10],
  ]) {
    const cx = await page
      .locator(
        `${grid} ${part('grid-row')}[data-row="${tipRow}"] [data-testid="graph-svg"] ${part('graph-node')}`,
      )
      .first()
      .getAttribute('cx');
    const laneStart = new RegExp(`(^|[ M])${cx}[, ]`);
    for (let row = tipRow; row <= lastRow; row++) {
      const ds = await webEvalAll(rowPaths(page, row), (els) =>
        els.map((el) => el.getAttribute('d') ?? ''),
      );
      expect(ds.some((d) => laneStart.test(d))).toBe(true);
    }
  }
});
