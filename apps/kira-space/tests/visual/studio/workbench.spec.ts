import { expect, studioTest as test } from '../../ui/fixtures';

test('workbench shell at rest (P6)', async ({ kira }) => {
  const { window } = kira;

  await expect(window.locator('[data-testid="project-panel"]')).toBeVisible();
  await expect(window.locator('[data-testid="tab-strip"]')).toBeVisible();
  await expect(window.locator('[data-testid="main-view"]')).toBeVisible();
  await expect(window.locator('[data-testid="status-bar"]')).toBeVisible();

  await expect(window).toHaveScreenshot('workbench-shell.png');
});
