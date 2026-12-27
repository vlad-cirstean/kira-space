import type { UiPage } from '@workbench/testing/ui/driver/api';

export function repoTab(page: UiPage, kind?: string) {
  return kind
    ? page.locator(`[data-testid="tab-strip-wrapper"] [data-testid="tab"][data-tab-kind="${kind}"]`)
    : page.locator('[data-testid="tab-strip-wrapper"] [data-testid="tab"]');
}

export function repoRowById(page: UiPage, id: string) {
  return page.locator(`[data-testid="repo-row"][data-repo-id="${id}"]`);
}
