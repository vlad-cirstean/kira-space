import type { UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';

// One shared copy of openSettings.

export async function openSettings(page: UiPage): Promise<void> {
  await page.click('[data-testid="open-settings"]');
  await expect(page.locator('[data-testid="settings-dialog"]')).toBeVisible();
}

export async function openKeptPane(page: UiPage): Promise<void> {
  await openSettings(page);
  await page.click('[data-testid="settings-section-Studio MCP variables"]');
}
