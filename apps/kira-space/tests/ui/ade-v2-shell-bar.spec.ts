import { expect, scroll, test, webEval } from './fixtures';
import { openPlan } from './support/adeV2';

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

test('at 1440px the top bar is one grid line', { tag: '@web' }, async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await page.setViewportSize({ width: 1440, height: 900 });
  const nav = page.locator(bar);
  await expect(nav).toHaveCSS('display', 'grid');
  const { height, tabbar } = await webEval(nav, (el) => {
    const probe = document.createElement('div');
    probe.style.height = 'var(--kira-tabbar-h)';
    document.body.appendChild(probe);
    const h = probe.getBoundingClientRect().height;
    probe.remove();
    return { height: el.getBoundingClientRect().height, tabbar: h };
  });
  expect(height).toBe(tabbar);
});
