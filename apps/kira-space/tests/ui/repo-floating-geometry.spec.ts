import { expect, test } from './fixtures';
import { openReviewListing, SHA_A } from './support/gitUiPortFixtures';

// One geometry case per floating mechanism of the shared git-ui stack (tooltip, dropdown menu,
// popover).

async function expandedRow(relaunch: Parameters<typeof openReviewListing>[0]) {
  const page = await openReviewListing(relaunch);
  const row = page.locator(`[data-testid="review-row-${SHA_A}"]`);
  await row.locator('[data-testid="review-row-header"]').click();
  await expect(row).toHaveAttribute('aria-expanded', 'true');
  return page;
}

test('a dropdown menu flips above the click point with no room below', async ({ relaunch }) => {
  const page = await expandedRow(relaunch);
  const fileRow = page.locator('[data-testid="file-tree"] [data-testid="file-tree-row"]', {
    hasText: 'example.ts',
  });
  await expect(fileRow).toBeVisible();
  const rowBox = await fileRow.boundingBox();
  if (!rowBox) throw new Error('file row has no box');
  const clickY = rowBox.y + rowBox.height / 2;

  const width = page.viewportSize()?.width ?? 1280;
  await page.setViewportSize({ width, height: Math.ceil(clickY + 10) });
  await fileRow.click({ button: 'right', position: { x: 10, y: rowBox.height / 2 } });

  const menu = page.getByRole('menu');
  await expect(menu).toBeVisible();
  const menuBox = await menu.boundingBox();
  if (!menuBox) throw new Error('menu has no box');
  expect(menuBox.y + menuBox.height).toBeLessThanOrEqual(clickY + 1);
  expect(menuBox.y).toBeGreaterThanOrEqual(0);
});

test('the base selector popover shifts back on-screen near the right edge', async ({
  relaunch,
}) => {
  const page = await openReviewListing(relaunch);
  const trigger = page.locator('[data-testid="base-selector"]');
  await expect(trigger).toBeVisible();
  const box = await trigger.boundingBox();
  if (!box) throw new Error('base-selector has no box');

  await page.setViewportSize({ width: Math.ceil(box.x + box.width + 20), height: 700 });
  await trigger.click();
  const panel = page.locator('[data-testid="base-selector-content"]');
  await expect(panel).toBeVisible();
  const panelBox = await panel.boundingBox();
  if (!panelBox) throw new Error('base selector panel has no box');
  const viewportWidth = page.viewportSize()?.width ?? Number.NaN;

  expect(panelBox.x).toBeGreaterThanOrEqual(0);
  expect(panelBox.x + panelBox.width).toBeLessThanOrEqual(viewportWidth);
});
