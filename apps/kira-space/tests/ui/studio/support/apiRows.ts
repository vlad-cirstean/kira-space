import type { UiLocator, UiPage } from '@workbench/testing/ui/driver/api';

export function collectionRow(page: UiPage, id: string): UiLocator {
  return page.locator(`[data-testid="collection-row"][data-id="${id}"]`);
}

export async function openVariablesTab(page: UiPage): Promise<void> {
  await page.click('[data-testid="api-environments"]');
}

export function matrixRow(page: UiPage, name: string): UiLocator {
  return page.locator(`[data-testid="matrix-row-${name}"]`);
}

export function matrixCell(page: UiPage, name: string, ownerId: string): UiLocator {
  return page.locator(`[data-testid="matrix-cell-${name}-${ownerId}"]`);
}

export async function openVariableHistory(page: UiPage, name: string): Promise<void> {
  await page.click(`[data-testid="matrix-row-menu-${name}"]`);
  await page.click('[data-testid="menu-item-history"]');
}
