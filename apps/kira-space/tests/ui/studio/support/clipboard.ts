import type { UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import { lastClipboardWrite, recordClipboard } from '@workbench/testing/ui/driver/helpers';
import { clipboard } from '@workbench/testing/ui/driver/ops';

// One shared copy of installClipboardSpy/lastClipboardWrite.

export const installClipboardSpy = recordClipboard;

export { lastClipboardWrite };

/** Reloads the app and returns to Studio. */
export async function installClipboardShim(page: UiPage): Promise<void> {
  await page.reload();
  await page.waitForSelector('[data-testid="status-bar"]');
  await page.locator('[data-testid="mode-tab"][data-mode="studio"]').click();
}

const SENTINEL = '__kira-clipboard-sentinel__';

export async function clipboardReset(page: UiPage): Promise<void> {
  await clipboard.write(page, SENTINEL);
}

export async function clipboardRead(page: UiPage): Promise<string> {
  let text = SENTINEL;
  await expect
    .poll(
      async () => {
        text = await clipboard.read(page);
        return text;
      },
      { timeout: 10_000, message: 'clipboard was never written' },
    )
    .not.toBe(SENTINEL);
  return text;
}
