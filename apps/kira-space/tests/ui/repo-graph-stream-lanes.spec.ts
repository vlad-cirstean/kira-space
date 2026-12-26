import { otherDriver } from '@workbench/testing/ui/driver/web';
import { expect, part, scroll, test, type UiPage, webEval } from './fixtures';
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

  // GPUI has no DOM to watch: its drawn rows are read after each chunk instead.
  const web = !otherDriver(page);
  await watchLanes(page);

  const viewport = page.locator(`${grid} ${part('grid-viewport-top')}`).first();
  let height = await scroll(viewport)
    .read()
    .then((s) => s.height);
  for (let released = 1; released < TOTAL / CHUNK; released++) {
    await gitStreamReleaseNext(page);
    if (!web) expect(await lanelessRows(page)).toBe(0);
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
  if (!web) return;
  const { laneless, seen } = await watched(page);
  expect(seen).toBeGreaterThan(0);
  expect(laneless).toBe(0);
});

/** Browser only: counts every graph cell as it mounts, and those mounted without a circle. */
async function watchLanes(page: UiPage): Promise<void> {
  if (otherDriver(page)) return;
  await webEval(page, () => {
    const w = window as unknown as { __laneless: number; __rowsSeen: number };
    w.__laneless = 0;
    w.__rowsSeen = 0;
    const check = (node: Node): void => {
      if (!(node instanceof Element)) return;
      for (const svg of node.matches('[data-testid="graph-svg"]')
        ? [node]
        : Array.from(node.querySelectorAll('[data-testid="graph-svg"]'))) {
        w.__rowsSeen++;
        if (!svg.querySelector('circle')) w.__laneless++;
      }
    };
    new MutationObserver((records) => {
      for (const record of records) for (const added of record.addedNodes) check(added);
    }).observe(document.querySelector('[data-testid="commit-grid"]') as Element, {
      childList: true,
      subtree: true,
    });
  });
}

async function watched(page: UiPage): Promise<{ laneless: number; seen: number }> {
  return webEval(page, () => {
    const w = window as unknown as { __laneless: number; __rowsSeen: number };
    return { laneless: w.__laneless, seen: w.__rowsSeen };
  });
}

/** Drawn graph cells without a node; -1 when none is drawn at all. */
async function lanelessRows(page: UiPage): Promise<number> {
  const cells = page.locator(`${grid} [data-testid="graph-svg"]`);
  const all = await cells.count();
  const lit = await cells.filter({ has: page.locator(part('graph-node')) }).count();
  return all === 0 ? -1 : all - lit;
}

async function expectAllRenderedRowsHaveLanes(page: UiPage): Promise<void> {
  if (otherDriver(page)) {
    await expect.poll(() => lanelessRows(page), { timeout: 10_000 }).toBe(0);
    return;
  }
  await expect
    .poll(
      () =>
        webEval(page, () => {
          const svgs = document.querySelectorAll(
            `${'[data-testid="commit-grid"]'} [data-testid="graph-svg"]`,
          );
          return svgs.length > 0 && Array.from(svgs).every((svg) => svg.querySelector('circle'));
        }),
      { timeout: 10_000 },
    )
    .toBe(true);
}
