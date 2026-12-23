import type { UiPage } from '@workbench/testing/ui/driver/api';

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
