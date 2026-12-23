import type { UiLocator, UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import { part } from '@workbench/testing/ui/driver/parts';
import { scroll, settle } from '@workbench/testing/ui/driver/web';

export function treeContainer(page: UiPage): UiLocator {
  return page.locator(`[data-testid="tree-background"] ${part('tree-list')}`);
}

export async function scrollAndSettle(
  container: UiLocator,
  mode: 'reset' | 'advance',
): Promise<void> {
  const page = container.page();
  const before = await scroll(container).read();
  const target = mode === 'reset' ? 0 : before.top + Math.max(200, before.clientHeight);
  if (target === before.top) return;
  await scroll(container).to({ top: target });
  await settle(page, 'the virtual list renders after its scroll');
}

// Scroll the row clear of the band's measured height, once, here.
async function clearStickyBand(
  page: UiPage,
  container: UiLocator,
  target: UiLocator,
): Promise<void> {
  if ((await target.count()) === 0) return;
  // findRow's fast path skips the scroll-search loop, so `target` can be present yet scrolled above
  // the viewport.
  await target.scrollIntoViewIfNeeded({ timeout: 5_000 });
  const band = page.locator('[data-testid="tree-sticky-band"]');
  if ((await band.count()) === 0) return;
  const bandBox = await band.boundingBox();
  if (!bandBox) return;
  let bandHeight = 0;
  for (const child of await band.locator(':scope > *').all()) {
    const box = await child.boundingBox();
    if (box) bandHeight = Math.max(bandHeight, box.y + box.height - bandBox.y);
  }
  if (bandHeight <= 0) return;
  const [targetBox, containerBox] = await Promise.all([
    target.boundingBox(),
    container.boundingBox(),
  ]);
  if (!targetBox || !containerBox) return;
  const occludedBottom = containerBox.y + bandHeight;
  if (targetBox.y >= occludedBottom) return;
  const shortfall = occludedBottom - targetBox.y;
  const { top } = await scroll(container).read();
  await scroll(container).to({ top: top + shortfall });
  await settleFrames(page);
}

export async function findRow(page: UiPage, path: string): Promise<UiLocator> {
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
    const at = await scroll(container).read();
    const atBottom = at.top + at.clientHeight >= at.height - 1;
    if (atBottom) break;
    await scrollAndSettle(container, 'advance');
  }
  await clearStickyBand(page, container, target);
  return target;
}

export async function expandRow(page: UiPage, path: string): Promise<UiLocator> {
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

export async function settleFrames(page: UiPage): Promise<void> {
  await settle(page, 'the screen catches up after a scroll or a drag');
}

export async function openRowMenu(page: UiPage, path: string): Promise<void> {
  const row = await findRow(page, path);
  await row.scrollIntoViewIfNeeded();
  await settleFrames(page);
  await row.click({ button: 'right' });
  await expect(page.locator('[data-testid="context-menu"]')).toBeVisible();
}

/** The connection row, optionally filtered by visible name. */
export function connectionRow(page: UiPage, name?: string): UiLocator {
  const base = page.locator('[data-testid="tree-row"][data-kind="connection"]');
  return name ? base.filter({ hasText: name }) : base;
}

export async function openBrowseLeaf(page: UiPage, path: string): Promise<void> {
  await page
    .locator(`[data-testid="browse-view"] [data-testid="browse-row"][data-path="${path}"]`)
    .click({ button: 'right' });
  await page.click('[data-testid="menu-item-open"]');
}

export async function dragRow(
  page: UiPage,
  from: UiLocator,
  to: UiLocator,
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
