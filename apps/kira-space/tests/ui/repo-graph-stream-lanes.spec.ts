import type { UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import { part } from '@workbench/testing/ui/driver/parts';
import { scroll } from '@workbench/testing/ui/driver/web';
import { test } from './fixtures';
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

  await page.evaluate(() => {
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

  const viewport = page.locator(`${grid} ${part('grid-viewport-top')}.slick-viewport-left`);
  let height = await scroll(viewport)
    .read()
    .then((s) => s.height);
  for (let released = 1; released < TOTAL / CHUNK; released++) {
    await gitStreamReleaseNext(page);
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
  const { laneless, seen } = await page.evaluate(() => {
    const w = window as unknown as { __laneless: number; __rowsSeen: number };
    return { laneless: w.__laneless, seen: w.__rowsSeen };
  });
  expect(seen).toBeGreaterThan(0);
  expect(laneless).toBe(0);
});

async function expectAllRenderedRowsHaveLanes(page: UiPage): Promise<void> {
  await expect
    .poll(
      () =>
        page.evaluate(() => {
          const svgs = document.querySelectorAll(
            `${'[data-testid="commit-grid"]'} [data-testid="graph-svg"]`,
          );
          return svgs.length > 0 && Array.from(svgs).every((svg) => svg.querySelector('circle'));
        }),
      { timeout: 10_000 },
    )
    .toBe(true);
}
