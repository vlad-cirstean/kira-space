import type { UiLocator, UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';

export async function center(handle: UiLocator): Promise<{ x: number; y: number }> {
  const box = await handle.boundingBox();
  if (!box) throw new Error('handle has no box');
  return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
}

export async function expectIdle(page: UiPage, handle: UiLocator): Promise<void> {
  await expect(handle).not.toHaveAttribute('data-state', 'drag');
  await expect(page.locator('[data-testid="main-panel"]')).not.toHaveCSS('pointer-events', 'none');
}

export async function openDock(page: UiPage): Promise<void> {
  await page.click('[data-testid="toggle-operations-panel"]');
  await expect(page.locator('[data-testid="operations-panel"]')).toBeVisible();
}
