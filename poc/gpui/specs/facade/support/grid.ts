// The locators of `apps/kira-space/tests/ui/studio/support/grid.ts` and the spec's own
// `gutterCell`, selector for selector.

import type { Page } from '@playwright/test';

export function gridCell(page: Page, row: number, column: string) {
  return page.locator(
    `[data-testid="data-grid"] [data-testid="grid-row"][data-row="${row}"] [data-testid="grid-cell"][data-column="${column}"]`,
  );
}

export function gutterCell(page: Page, row: number) {
  return page.locator(
    `[data-testid="data-grid"] .slick-row[data-row="${row}"] [data-testid="grid-gutter-cell"]`,
  );
}
