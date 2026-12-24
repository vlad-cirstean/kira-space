import { expect as webExpect } from '@playwright/test';
import type { UiPage } from '@workbench/testing/ui/driver/api';
import { onWeb } from '@workbench/testing/ui/driver/web';

/** The gap above the dock is the resize handle's, never a margin under the project panel. A mark
 * has no margin, so only the browser answers. */
export async function expectNoMarginUnderProjectPanel(page: UiPage): Promise<void> {
  await onWeb(page, (web) =>
    webExpect(web.locator('[data-testid="project-panel"]')).toHaveCSS('margin-bottom', '0px'),
  );
}
