/** What a support helper that is web by nature goes through, so it typechecks on the neutral
 * surface and fails loudly on a driver with no browser. */
import type { Locator } from '@playwright/test';
import type { UiLocator, UiPage } from '@workbench/testing/ui/driver/api';
import { clipboard, onWeb, webPage } from './driver/web';

/** The Playwright locator; throws on another driver. */
export function webLocator(locator: UiLocator): Locator {
  webPage(locator.page());
  return locator as Locator;
}

/** The app picks Cmd or Ctrl from the UA, which Linux WebKit reports as macOS. Without a browser
 * the host's platform decides. */
export async function isMacUserAgent(page: UiPage): Promise<boolean> {
  let mac = process.platform === 'darwin';
  await onWeb(page, async (web) => {
    mac = await web.evaluate(() => navigator.userAgent.includes('Mac'));
  });
  return mac;
}

/** `Date.now()` as the app sees it. */
export async function appNow(page: UiPage): Promise<number> {
  let now = Date.now();
  await onWeb(page, async (web) => {
    now = await web.evaluate(() => Date.now());
  });
  return now;
}

/** Records every clipboard write; `lazy` and `image` also stub `ClipboardItem` writes. Another
 * driver keeps its own clipboard, so nothing is installed there. */
export async function recordClipboard(
  page: UiPage,
  opts: { lazy?: boolean; image?: boolean } = {},
): Promise<void> {
  await onWeb(page, (web) =>
    web.evaluate(
      ({ lazy, image }) => {
        const w = window as unknown as { __clipboard: string[]; __clipboardImages: Blob[] };
        w.__clipboard = [];
        w.__clipboardImages = [];
        navigator.clipboard.writeText = (text: string) => {
          w.__clipboard.push(text);
          return Promise.resolve();
        };
        if (lazy) {
          navigator.clipboard.write = async (items: ClipboardItem[]) => {
            for (const item of items) {
              const blob = await item.getType('text/plain');
              w.__clipboard.push(await blob.text());
            }
          };
        }
        if (image) {
          navigator.clipboard.write = async (items: ClipboardItem[]) => {
            for (const item of items) w.__clipboardImages.push(await item.getType('image/png'));
          };
        }
      },
      { lazy: opts.lazy ?? false, image: opts.image ?? false },
    ),
  );
}

/** The last recorded write, or the clipboard itself where nothing records. */
export const lastClipboardWrite = (page: UiPage): Promise<string> => clipboard.read(page);

/** Every write since `recordClipboard`. Web only: a clipboard keeps no history. */
export async function clipboardWrites(page: UiPage): Promise<string[]> {
  return webPage(page).evaluate(() => (window as unknown as { __clipboard: string[] }).__clipboard);
}
