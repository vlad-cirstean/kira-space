import { expect, part, scroll, test, type UiPage } from './fixtures';
import { gitStreamEmit, gitStreamReleaseNext } from './support/gitStreamMock';
import {
  chunkedRows,
  manyRowShas,
  openPortGraph,
  PORT_CONTROL,
  PORT_REPO,
  realisticRows,
  refsAtTip,
} from './support/gitUiPortFixtures';

// While history streams in, no row paints before its lanes exist: plan and layout land together.

const grid = '[data-testid="commit-grid"]';
const TOTAL = 1500;
const CHUNK = 250;

test('rows never render without their lanes while later chunks keep streaming in', async ({
  relaunch,
}) => {
  const page = await openPortGraph(relaunch, {
    control: PORT_CONTROL,
    chunks: chunkedRows(realisticRows(TOTAL), CHUNK),
    holdAfter: 1,
    results: { 'refs.list': refsAtTip(manyRowShas(0)) },
  });
  await page.setViewportSize({ width: 1280, height: 760 });
  await expect(page.locator(`${grid} ${part('grid-row')}[data-row="0"]`)).toBeVisible();

  const viewport = page.locator(`${grid} ${part('grid-viewport-top')}`).first();
  let height = await scroll(viewport)
    .read()
    .then((s) => s.height);
  for (let released = 1; released < TOTAL / CHUNK; released++) {
    await gitStreamReleaseNext(page);
    expect(await lanelessRows(page)).toBe(0);
    if (released === 3) {
      await gitStreamEmit(page, 'repo.changed', {
        repoId: PORT_REPO.repoId,
        kind: 'refsChanged',
      });
    }
    await expect
      .poll(
        () =>
          scroll(viewport)
            .read()
            .then((s) => s.height),
        { timeout: 5000 },
      )
      .toBeGreaterThan(height);
    height = await scroll(viewport)
      .read()
      .then((s) => s.height);
  }

  await expectAllRenderedRowsHaveLanes(page);
});

/** Drawn graph cells without a node; -1 when none is drawn at all. */
async function lanelessRows(page: UiPage): Promise<number> {
  const cells = page.locator(`${grid} [data-testid="graph-svg"]`);
  const all = await cells.count();
  const lit = await cells.filter({ has: page.locator(part('graph-node')) }).count();
  return all === 0 ? -1 : all - lit;
}

async function expectAllRenderedRowsHaveLanes(page: UiPage): Promise<void> {
  await expect.poll(() => lanelessRows(page), { timeout: 10_000 }).toBe(0);
}
