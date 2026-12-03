import { expect, studioTest as test } from '../fixtures';

// Ported from tests/e2e/smoke.spec.ts. The app-name assertion has no analogue here (no Electron `app` object; the display name is a packaged-build property): it stays a manual macOS check.
test('workbench launches with all chrome regions and a healthy engine', async ({
  kira,
  consoleErrors,
}) => {
  const { window } = kira;

  const alwaysPresent = ['project-panel', 'tab-strip', 'main-view', 'status-bar'];
  for (const testid of alwaysPresent) {
    await expect(window.locator(`[data-testid="${testid}"]`)).toBeVisible();
  }

  // The cell editor panel is driven by cell selection, not a fixed shell region: with nothing open it starts hidden.
  await expect(window.locator('[data-testid="cell-editor"]')).toHaveCount(0);

  await expect(window.locator('[data-testid="operations-panel"]')).toHaveCount(0);
  await window.click('[data-testid="toggle-operations-panel"]');
  await expect(window.locator('[data-testid="operations-panel"]')).toBeVisible();

  await window.screenshot({ path: 'test-results/screenshots/workbench.png' });

  expect(consoleErrors).toEqual([]);
});
