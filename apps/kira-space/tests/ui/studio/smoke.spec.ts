import { expect } from '@workbench/testing/ui/driver/expect';
import { studioTest as test } from '../fixtures';

// Ported from tests/e2e/smoke.spec.ts. The app-name assertion has no analogue here: it stays a
// manual macOS check.
test('workbench launches with all chrome regions and a healthy engine', async ({
  kira,
  consoleErrors,
}) => {
  const { window } = kira;

  const alwaysPresent = ['project-panel', 'tab-strip', 'main-view', 'status-bar'];
  for (const testid of alwaysPresent) {
    await expect(window.locator(`[data-testid="${testid}"]`)).toBeVisible();
  }

  await expect(window.locator('[data-testid="cell-editor"]')).toHaveCount(0);

  await expect(window.locator('[data-testid="operations-panel"]')).toHaveCount(0);
  await window.click('[data-testid="toggle-operations-panel"]');
  await expect(window.locator('[data-testid="operations-panel"]')).toBeVisible();

  await window.screenshot({ path: 'test-results/screenshots/workbench.png' });

  expect(consoleErrors).toEqual([]);
});
