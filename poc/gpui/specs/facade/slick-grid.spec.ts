// Two bodies and one helper copied from
// apps/kira-space/tests/ui/studio/slick-grid.spec.ts; only the imports differ.
// `bodies.spec.ts` fails on any other difference.

import { expect, studioTest as test } from './fixtures';
import { gridCell, gutterCell } from './support/grid';
import { CONTROL, connectAndOpenSpikeGrid, PORT } from './support/spikeGrid';

function rightViewport(page: import('@playwright/test').Page) {
  return page.locator('[data-testid="data-grid"] .slick-viewport');
}

test('P182 — keyboard navigation past the right edge keeps the active cell clear of the pinned gutter and the edge', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndOpenSpikeGrid(page);
  const viewport = rightViewport(page);
  await gridCell(page, 0, 'id').click();
  for (let i = 0; i < 12; i++) await page.keyboard.press('ArrowRight');
  await expect.poll(() => viewport.evaluate((el) => el.scrollLeft)).toBeGreaterThan(0);
  const fit = await viewport.evaluate((el) => {
    const active = el.querySelector('.grid-canvas .slick-cell.active');
    if (!active) throw new Error('no active cell');
    const a = active.getBoundingClientRect();
    const v = Element.prototype.getBoundingClientRect.call(el);
    const gutter = el.querySelector('.kira-gutter')?.getBoundingClientRect();
    return {
      rightGap: v.right - (v.width - el.clientWidth) - a.right,
      leftGap: a.left - (gutter?.right ?? v.left),
    };
  });
  expect(fit.rightGap).toBeGreaterThanOrEqual(-1);
  expect(fit.leftGap).toBeGreaterThanOrEqual(-1);
});

test('P182 — the wheel over the gutter scrolls the grid', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndOpenSpikeGrid(page);
  const viewport = rightViewport(page);
  const box = await gutterCell(page, 2).boundingBox();
  if (!box) throw new Error('gutter cell has no bounding box');
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.wheel(0, 300);
  await expect.poll(() => viewport.evaluate((el) => el.scrollTop)).toBeGreaterThan(0);
});
