import type { UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';

// Always a Teleported HTML dialog, never Electron's native one.
export async function acceptConfirm(page: UiPage): Promise<void> {
  const dialog = page.locator('[data-testid="confirm-dialog"]');
  await expect(dialog).toBeVisible();
  await page.click('[data-testid="confirm-dialog-confirm"]');
  await expect(dialog).toHaveCount(0);
}

export async function cancelConfirm(page: UiPage): Promise<void> {
  const dialog = page.locator('[data-testid="confirm-dialog"]');
  await expect(dialog).toBeVisible();
  await page.click('[data-testid="confirm-dialog-close"]');
  await expect(dialog).toHaveCount(0);
}

export async function chooseSecondary(page: UiPage): Promise<void> {
  const dialog = page.locator('[data-testid="confirm-dialog"]');
  await expect(dialog).toBeVisible();
  await page.click('[data-testid="confirm-dialog-secondary"]');
  await expect(dialog).toHaveCount(0);
}
