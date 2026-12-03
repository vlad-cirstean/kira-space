import { expect, type Page } from '@playwright/test';

// Always a Teleported HTML dialog, never Electron's native one.
export async function acceptConfirm(page: Page): Promise<void> {
  const dialog = page.locator('[data-testid="confirm-dialog"]');
  await expect(dialog).toBeVisible();
  await page.click('[data-testid="confirm-dialog-confirm"]');
  await expect(dialog).toHaveCount(0);
}

export async function cancelConfirm(page: Page): Promise<void> {
  const dialog = page.locator('[data-testid="confirm-dialog"]');
  await expect(dialog).toBeVisible();
  await page.click('[data-testid="confirm-dialog-close"]');
  await expect(dialog).toHaveCount(0);
}

export async function chooseSecondary(page: Page): Promise<void> {
  const dialog = page.locator('[data-testid="confirm-dialog"]');
  await expect(dialog).toBeVisible();
  await page.click('[data-testid="confirm-dialog-secondary"]');
  await expect(dialog).toHaveCount(0);
}
