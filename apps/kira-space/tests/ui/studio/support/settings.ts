import type { Page } from '@playwright/test';
import { expect } from '../../fixtures';

// One shared copy of openSettings.

export async function openSettings(page: Page): Promise<void> {
  await page.click('[data-testid="open-settings"]');
  await expect(page.locator('[data-testid="settings-dialog"]')).toBeVisible();
}

export async function openKeptPane(page: Page): Promise<void> {
  await openSettings(page);
  await page.click('[data-testid="settings-section-Studio MCP variables"]');
}
