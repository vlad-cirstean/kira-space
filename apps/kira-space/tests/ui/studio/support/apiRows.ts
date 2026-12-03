import type { Locator, Page } from '@playwright/test';

export function collectionRow(page: Page, id: string): Locator {
  return page.locator(`[data-testid="collection-row"][data-id="${id}"]`);
}

export async function openVariablesTab(page: Page): Promise<void> {
  await page.click('[data-testid="api-environments"]');
}

export function matrixRow(page: Page, name: string): Locator {
  return page.locator(`[data-testid="matrix-row-${name}"]`);
}

export function matrixCell(page: Page, name: string, ownerId: string): Locator {
  return page.locator(`[data-testid="matrix-cell-${name}-${ownerId}"]`);
}

export async function openVariableHistory(page: Page, name: string): Promise<void> {
  await page.click(`[data-testid="matrix-row-menu-${name}"]`);
  await page.click('[data-testid="menu-item-history"]');
}
