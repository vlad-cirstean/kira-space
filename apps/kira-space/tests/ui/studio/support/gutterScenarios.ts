// Pinned-gutter checks, run against the web grid and the GPUI one.

import type { UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import { part } from '@workbench/testing/ui/driver/parts';
import { scroll } from '@workbench/testing/ui/driver/web';
import { gridCell, gutterCell, rightViewport } from './grid';

export async function expectActiveCellClearsGutter(page: UiPage): Promise<void> {
  const viewport = rightViewport(page);
  await gridCell(page, 0, 'id').click();
  for (let i = 0; i < 12; i++) await page.keyboard.press('ArrowRight');
  await expect
    .poll(() =>
      scroll(viewport)
        .read()
        .then((s) => s.left),
    )
    .toBeGreaterThan(0);
  const active = await viewport.locator(part('grid-cell-active')).first().boundingBox();
  const view = await viewport.boundingBox();
  const { clientWidth } = await scroll(viewport).read();
  const gutter = viewport.locator(part('grid-gutter'));
  const gutterBox = (await gutter.count()) > 0 ? await gutter.first().boundingBox() : null;
  if (!active || !view) throw new Error('no active cell');
  const scrollbar = view.width - clientWidth;
  const fit = {
    rightGap: view.x + view.width - scrollbar - (active.x + active.width),
    leftGap: active.x - (gutterBox ? gutterBox.x + gutterBox.width : view.x),
  };
  expect(fit.rightGap).toBeGreaterThanOrEqual(-1);
  expect(fit.leftGap).toBeGreaterThanOrEqual(-1);
}

export async function expectWheelOverGutterScrolls(page: UiPage): Promise<void> {
  const viewport = rightViewport(page);
  const box = await gutterCell(page, 2).boundingBox();
  if (!box) throw new Error('gutter cell has no bounding box');
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.wheel(0, 300);
  await expect
    .poll(() =>
      scroll(viewport)
        .read()
        .then((s) => s.top),
    )
    .toBeGreaterThan(0);
}
