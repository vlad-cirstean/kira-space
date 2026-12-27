import type { UiLocator, UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';

/** The open context menu's item ids in order, separators included. */
export async function menuItemIds(page: UiPage): Promise<string[]> {
  const menu = page.locator('[data-testid="context-menu"]');
  const items = await menu
    .locator(
      '[data-testid^="menu-item-"]:not([data-testid$="-shortcut"]), [data-slot="dropdown-menu-separator"]',
    )
    .all();
  return Promise.all(
    items.map(async (el) =>
      (await el.getAttribute('data-slot')) === 'dropdown-menu-separator'
        ? '--separator--'
        : ((await el.getAttribute('data-testid')) ?? '').replace('menu-item-', ''),
    ),
  );
}

/** Shift+F10 opens the focused row's menu, and Escape gives the row the focus back. */
export async function expectMenuByKeys(page: UiPage, row: UiLocator): Promise<void> {
  const menu = page.locator('[data-testid="context-menu"]');
  await page.keyboard.press('Shift+F10');
  await expect(menu).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(menu).toHaveCount(0);
  await expect(row).toBeFocused();
}

/** Keys only, from the first row: Down and Enter choose the second, Shift+F10 opens its menu. */
export async function stepListByKeys(page: UiPage, rows: UiLocator): Promise<void> {
  const second = rows.nth(1);
  await rows.first().focus();
  await page.keyboard.press('ArrowDown');
  await expect(second).toBeFocused();
  await page.keyboard.press('Enter');
  await expectMenuByKeys(page, second);
}
