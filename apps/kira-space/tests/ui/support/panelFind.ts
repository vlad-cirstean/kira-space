import type { UiLocator, UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import { isMacUserAgent } from '@workbench/testing/ui/webOnly';

// The app picks Cmd or Ctrl from the UA, which Linux WebKit reports as macOS.
export async function pressFind(page: UiPage): Promise<void> {
  const mac = await isMacUserAgent(page);
  await page.keyboard.press(mac ? 'Meta+F' : 'Control+F');
}

/** Cmd/Ctrl+F with focus on `from` reveals and focuses `field`; a second press selects its text. */
export async function expectPanelFind(
  page: UiPage,
  from: UiLocator,
  field: UiLocator,
): Promise<void> {
  await from.focus();
  await pressFind(page);
  await expect(field).toBeVisible();
  await expect(field).toBeFocused();
  await page.keyboard.type('ab');
  await expect(field).toHaveValue('ab');
  await pressFind(page);
  await expect(field).toBeFocused();
  await page.keyboard.type('c');
  await expect(field).toHaveValue('c');
}
