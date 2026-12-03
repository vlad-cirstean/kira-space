import type { Locator, Page } from '@playwright/test';
import { expect } from '../../fixtures';

export function treeContainer(page: Page): Locator {
  return page.locator('[data-testid="tree-background"] .virtual-list');
}

export async function scrollAndSettle(
  container: Locator,
  mode: 'reset' | 'advance',
): Promise<void> {
  await container.evaluate(
    (el, m) =>
      new Promise<void>((resolve) => {
        const before = el.scrollTop;
        const target = m === 'reset' ? 0 : before + Math.max(200, el.clientHeight);
        if (target === before) {
          resolve();
          return;
        }
        const onScroll = () => {
          el.removeEventListener('scroll', onScroll);
          resolve();
        };
        el.addEventListener('scroll', onScroll);
        el.scrollTop = target;
        setTimeout(() => {
          el.removeEventListener('scroll', onScroll);
          resolve();
        }, 300);
      }),
    mode,
  );
}

// Scroll the row clear of the band's measured height, once, here.
async function clearStickyBand(page: Page, container: Locator, target: Locator): Promise<void> {
  if ((await target.count()) === 0) return;
  // findRow's fast path (row already in the DOM via overscan) skips the scroll-search loop, so `target` can be present yet scrolled fully above the viewport.
  await expect(async () => {
    await target.scrollIntoViewIfNeeded();
  }).toPass({ timeout: 5_000 });
  const band = page.locator('[data-testid="tree-sticky-band"]');
  if ((await band.count()) === 0) return;
  const bandHeight = await band.evaluate((el) => {
    const bandTop = el.getBoundingClientRect().top;
    let bottom = 0;
    for (const child of Array.from(el.children)) {
      bottom = Math.max(bottom, child.getBoundingClientRect().bottom - bandTop);
    }
    return bottom;
  });
  if (bandHeight <= 0) return;
  const [targetBox, containerBox] = await Promise.all([
    target.boundingBox(),
    container.boundingBox(),
  ]);
  if (!targetBox || !containerBox) return;
  const occludedBottom = containerBox.y + bandHeight;
  if (targetBox.y >= occludedBottom) return;
  const shortfall = occludedBottom - targetBox.y;
  await container.evaluate((el, delta) => {
    el.scrollTop += delta;
  }, shortfall);
  await settleFrames(page);
}

// The project tree is virtualized (VirtualList.vue): a row not scrolled into view is not in the DOM.
export async function findRow(page: Page, path: string): Promise<Locator> {
  const container = treeContainer(page);
  const target = page.locator(`[data-testid="tree-row"][data-path="${path}"]`);
  if ((await target.count()) > 0) {
    try {
      await clearStickyBand(page, container, target);
      return target;
    } catch {
      // Falling through to the scroll-search loop below, which drives the scroll, recovers it.
    }
  }
  await scrollAndSettle(container, 'reset');
  for (let i = 0; i < 80; i++) {
    if ((await target.count()) > 0) break;
    const atBottom = await container.evaluate(
      (el) => el.scrollTop + el.clientHeight >= el.scrollHeight - 1,
    );
    if (atBottom) break;
    await scrollAndSettle(container, 'advance');
  }
  await clearStickyBand(page, container, target);
  return target;
}

export async function expandRow(page: Page, path: string): Promise<Locator> {
  const row = await findRow(page, path);
  await expect(row).toBeVisible();
  await row.locator('[data-testid="tree-twisty"]').click();
  await expect(
    row.locator('[data-testid="tree-twisty"] [data-testid="tree-row-spinner"]'),
  ).toHaveCount(0, {
    timeout: 15_000,
  });
  return row;
}

export async function settleFrames(page: Page): Promise<void> {
  await page.evaluate(
    () =>
      new Promise<void>((resolve) => {
        requestAnimationFrame(() => requestAnimationFrame(() => resolve()));
      }),
  );
}

// Scroll the row fully into view first and wait out the resulting event, so the following click has nothing left to scroll.
export async function openRowMenu(page: Page, path: string): Promise<void> {
  const row = await findRow(page, path);
  await row.scrollIntoViewIfNeeded();
  await settleFrames(page);
  await row.click({ button: 'right' });
  await expect(page.locator('[data-testid="context-menu"]')).toBeVisible();
}

/** The connection row, optionally filtered by visible name. */
export function connectionRow(page: Page, name?: string): Locator {
  const base = page.locator('[data-testid="tree-row"][data-kind="connection"]');
  return name ? base.filter({ hasText: name }) : base;
}

export async function openBrowseLeaf(page: Page, path: string): Promise<void> {
  await page
    .locator(`[data-testid="browse-view"] [data-testid="browse-row"][data-path="${path}"]`)
    .click({ button: 'right' });
  await page.click('[data-testid="menu-item-open"]');
}

export async function dragRow(
  page: Page,
  from: Locator,
  to: Locator,
  fraction: number,
): Promise<void> {
  const src = await from.boundingBox();
  const dst = await to.boundingBox();
  if (!src || !dst) throw new Error('row has no box');
  const x = src.x + src.width * 0.6;
  await page.mouse.move(x, src.y + src.height / 2);
  await page.mouse.down();
  await page.mouse.move(x, src.y + src.height / 2 + 10, { steps: 4 });
  await page.mouse.move(x, dst.y + dst.height * fraction, { steps: 10 });
  await settleFrames(page);
}
