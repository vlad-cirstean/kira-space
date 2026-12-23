import type { UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import { clipboard, onWeb, webPage } from '@workbench/testing/ui/driver/web';
import { lastClipboardWrite, recordClipboard } from '@workbench/testing/ui/webOnly';

// One shared copy of installClipboardSpy/lastClipboardWrite.

/** Off by default: Monaco's own copy calls `write` too and fails on the stub. */
export const installClipboardSpy = recordClipboard;

export { lastClipboardWrite };

/**
 * Replaces `navigator.clipboard` with an in-memory stub: WebKit refuses an ungestured `readText()`.
 * Install before page load.
 */
export const CLIPBOARD_SHIM = `(() => {
  let text = '';
  const clip = {
    writeText: (t) => { text = String(t); return Promise.resolve(); },
    readText: () => Promise.resolve(text),
  };
  Object.defineProperty(navigator, 'clipboard', { value: clip, configurable: true });
})();`;

export async function installClipboardShim(page: UiPage): Promise<void> {
  await onWeb(page, (web) => web.addInitScript(CLIPBOARD_SHIM));
  await page.reload();
  await page.waitForSelector('[data-testid="status-bar"]');
  await page.locator('[data-testid="mode-tab"][data-mode="studio"]').click();
}

// WebKit refuses an ungestured `readText()`, so a pass-through recorder wraps `writeText` and logs
// each write.
const SENTINEL = '__kira-clipboard-sentinel__';

type RealClipboardLog = { entries: { ok?: string; err?: string }[]; read: number };

export async function prepareRealClipboard(page: UiPage, browserName: string): Promise<void> {
  if (browserName === 'chromium') {
    await onWeb(page, (web) =>
      web.context().grantPermissions(['clipboard-read', 'clipboard-write']),
    );
    return;
  }
  await onWeb(page, (web) =>
    web.addInitScript(() => {
      const log: RealClipboardLog = { entries: [], read: 0 };
      (window as unknown as { __realClipboard: RealClipboardLog }).__realClipboard = log;
      const clip = navigator.clipboard;
      const orig = clip.writeText.bind(clip);
      clip.writeText = async (text: string) => {
        try {
          await orig(text);
          log.entries.push({ ok: text });
        } catch (err) {
          log.entries.push({ err: String(err) });
          throw err;
        }
      };
    }),
  );
}

export async function clipboardReset(page: UiPage, browserName: string): Promise<void> {
  if (browserName !== 'chromium') return;
  await clipboard.write(page, SENTINEL);
}

export async function clipboardRead(page: UiPage, browserName: string): Promise<string> {
  if (browserName === 'chromium') {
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
  const handle = await webPage(page).waitForFunction(() => {
    const log = (window as unknown as { __realClipboard: RealClipboardLog }).__realClipboard;
    const entry = log.entries[log.read];
    if (!entry) return null;
    log.read++;
    return entry;
  });
  const entry = (await handle.jsonValue()) as { ok?: string; err?: string };
  if (entry.err !== undefined) throw new Error(`clipboard write rejected: ${entry.err}`);
  return entry.ok ?? '';
}
