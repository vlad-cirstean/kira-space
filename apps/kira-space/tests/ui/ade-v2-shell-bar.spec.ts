import { expect, scroll, test } from './fixtures';
import { openPlan } from './support/adeV2';
import { expectGridBar, token } from './support/twoDrivers';

// The shell top bar keeps every control reachable: it wraps when narrow.

const bar = '[data-testid="ade-shell-bar"]';
const controls = `${bar} [data-testid^="ade-tab-"], ${bar} [data-testid="ade-capture"], ${bar} [data-testid="ade-add"]`;

test('at 900px every top bar control is visible and inside the window', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await page.setViewportSize({ width: 900, height: 800 });
  const all = page.locator(controls);
  expect(await all.count()).toBeGreaterThanOrEqual(7);
  for (let i = 0; i < (await all.count()); i++) await expect(all.nth(i)).toBeVisible();
  const boxes = await Promise.all(
    (await all.all()).map(async (e) => {
      const r = await e.boundingBox();
      if (!r) throw new Error('control has no box');
      return { left: r.x, right: r.x + r.width, top: r.y, bottom: r.y + r.height };
    }),
  );
  const size = page.viewportSize();
  const view = { w: size?.width ?? 0, h: size?.height ?? 0 };
  for (const b of boxes) {
    expect(b.left).toBeGreaterThanOrEqual(0);
    expect(b.right).toBeLessThanOrEqual(view.w);
    expect(b.top).toBeGreaterThanOrEqual(0);
    expect(b.bottom).toBeLessThanOrEqual(view.h);
  }
  const { width, clientWidth } = await scroll(page.locator(bar)).read();
  const fits = width <= clientWidth;
  expect(fits).toBe(true);
});

test('at 1440px the top bar is one grid line', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await page.setViewportSize({ width: 1440, height: 900 });
  const nav = page.locator(bar);
  await expectGridBar(nav);
  expect((await nav.boundingBox())?.height).toBe(Number.parseFloat(token('--kira-bar-h')));
  const centres: number[] = [];
  for (const control of await page.locator(controls).all()) {
    const box = await control.boundingBox();
    if (box) centres.push(box.y + box.height / 2);
  }
  expect(centres.length).toBeGreaterThanOrEqual(7);
  expect(Math.max(...centres) - Math.min(...centres)).toBeLessThanOrEqual(1);
});
