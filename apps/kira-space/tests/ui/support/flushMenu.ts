import { expect as webExpect } from '@playwright/test';
import type { UiPage } from '@workbench/testing/ui/driver/api';
import { onWeb } from '@workbench/testing/ui/driver/web';

/** `PopoverContent flush`: no padding or row gap of its own. A mark has neither, so only the
 * browser answers. */
export async function expectFlushAddMenu(page: UiPage): Promise<void> {
  await onWeb(page, async (web) => {
    const menu = web.locator('[data-testid="ade-card-add-menu"]');
    await webExpect(menu).toHaveCSS('padding-top', '0px');
    await webExpect(menu).toHaveCSS('row-gap', '0px');
  });
}
