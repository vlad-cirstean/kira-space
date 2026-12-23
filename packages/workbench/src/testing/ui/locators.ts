import type { UiLocator, UiPage } from '@workbench/testing/ui/driver/api';

/** The element with `data-testid="<id>"`: the one locator spelling every UI spec uses. */
export function tid(page: UiPage, id: string): UiLocator {
  return page.locator(`[data-testid="${id}"]`);
}
