import { expect } from '@playwright/test';
import { test } from '../ui/fixtures';

// No shared openSettings() helper exists; repo-workspace.spec.ts inlines the same two lines.
const sections = ['Appearance', 'Git', 'Advanced'] as const;

for (const section of sections) {
  test(`settings dialog: ${section} pane (P110 I2-1b)`, async ({ relaunch }) => {
    const { window } = await relaunch();
    await window.click('[data-testid="open-settings"]');
    await expect(window.locator('[data-testid="settings-dialog"]')).toBeVisible();
    if (section !== 'Appearance') {
      await window.click(`[data-testid="settings-section-${section}"]`);
    }
    await expect(window.locator('[data-testid="settings-dialog"]')).toHaveScreenshot(
      `settings-${section.toLowerCase().replace(/\s+/g, '-')}.png`,
    );
  });
}
