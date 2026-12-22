// Pinned-gutter checks, also run by `apps/kira-space-gpui/specs/facade` against the GPUI grid: keep
// them to the page members that facade implements.

import { expect, type Page } from '@playwright/test';
import { gridCell, gutterCell, rightViewport } from './grid';

export async function expectActiveCellClearsGutter(page: Page): Promise<void> {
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
}

export async function expectWheelOverGutterScrolls(page: Page): Promise<void> {
  const viewport = rightViewport(page);
  const box = await gutterCell(page, 2).boundingBox();
  if (!box) throw new Error('gutter cell has no bounding box');
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.wheel(0, 300);
  await expect.poll(() => viewport.evaluate((el) => el.scrollTop)).toBeGreaterThan(0);
}
