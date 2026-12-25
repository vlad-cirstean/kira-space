/** What a support helper that is web by nature goes through, so it typechecks on the neutral
 * surface and fails loudly on a driver with no browser. */
import type { CDPSession, Locator, Route } from '@playwright/test';
import type { UiLocator, UiPage } from '@workbench/testing/ui/driver/api';
import { clipboard, onWeb, otherDriver, style, webPage } from './driver/web';

export type { CDPSession } from '@playwright/test';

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
  const driver = otherDriver(page);
  return driver ? driver.now() : webPage(page).evaluate(() => Date.now());
}

/** Records every clipboard write; `lazy` and `image` also stub `ClipboardItem` writes. Another
 * driver keeps its own clipboard, which is emptied instead. */
export async function recordClipboard(
  page: UiPage,
  opts: { lazy?: boolean; image?: boolean } = {},
): Promise<void> {
  await otherDriver(page)?.clipboardReset();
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

/** Every write since `recordClipboard`. Another driver's clipboard keeps no history, so there it
 * is the one value held since the reset. */
export async function clipboardWrites(page: UiPage): Promise<string[]> {
  const other = otherDriver(page);
  if (other) {
    const text = await other.clipboardRead(page);
    return text ? [text] : [];
  }
  return webPage(page).evaluate(() => (window as unknown as { __clipboard: string[] }).__clipboard);
}

type El = HTMLElement | SVGElement;

/** `page.evaluate` and `locator.evaluate`, for what only a browser can read. Throws elsewhere. */
export function webEval<R>(page: UiPage, run: () => R | Promise<R>): Promise<R>;
export function webEval<R, A>(page: UiPage, run: (arg: A) => R | Promise<R>, arg: A): Promise<R>;
export function webEval<R, E extends El = El>(
  locator: UiLocator,
  run: (el: E) => R | Promise<R>,
): Promise<R>;
export function webEval<R, A, E extends El = El>(
  locator: UiLocator,
  run: (el: E, arg: A) => R | Promise<R>,
  arg: A,
): Promise<R>;
export async function webEval(
  target: UiPage | UiLocator,
  run: unknown,
  arg?: unknown,
): Promise<unknown> {
  const web = 'mouse' in target ? webPage(target) : webLocator(target);
  return (web.evaluate as (run: unknown, arg: unknown) => Promise<unknown>).call(web, run, arg);
}

/** `locator.evaluateAll`. */
export async function webEvalAll<R, A = undefined, E extends El = El>(
  locator: UiLocator,
  run: (els: E[], arg: A) => R | Promise<R>,
  arg?: A,
): Promise<R> {
  return webLocator(locator).evaluateAll(run as never, arg) as Promise<R>;
}

export const cdpSession = (page: UiPage): Promise<CDPSession> => {
  const web = webPage(page);
  return web.context().newCDPSession(web);
};

export const webRoute = (
  page: UiPage,
  url: string,
  handler: (route: Route) => unknown,
): Promise<unknown> => webPage(page).route(url, handler);

export async function webInitScript<A>(page: UiPage, run: (arg: A) => void, arg: A): Promise<void> {
  await webPage(page).addInitScript(run as never, arg as never);
}

export { storedItem } from './driver/web';

/** A window or document event the app listens for (`blur`, `focus`, `visibilitychange`). Another
 * driver only has the window's activation. */
export async function windowEvent(page: UiPage, type: string): Promise<void> {
  const driver = otherDriver(page);
  if (driver && (type === 'blur' || type === 'focus')) {
    await driver.windowActive(type === 'focus');
    return;
  }
  // A window that shows itself again is one that was left and is come back to.
  if (driver && type === 'visibilitychange') {
    await driver.windowActive(false);
    await driver.windowActive(true);
    return;
  }
  await webPage(page).evaluate((name) => {
    if (name === 'visibilitychange') {
      document.dispatchEvent(new Event(name, { bubbles: true }));
    } else {
      window.dispatchEvent(new Event(name));
    }
  }, type);
}

export const selectedText = (page: UiPage): Promise<string> =>
  webPage(page).evaluate(() => String(window.getSelection() ?? ''));

export const tagName = (locator: UiLocator): Promise<string> =>
  webLocator(locator).evaluate((el) => el.tagName);

/** The `title` a browser shows on hover; null on another driver, which has no such thing. */
export const nativeTitle = (locator: UiLocator): Promise<string | null> =>
  otherDriver(locator.page()) ? Promise.resolve(null) : locator.getAttribute('title');

/** A DOM click: no scroll, no focus change. */
export async function domClick(locator: UiLocator): Promise<void> {
  const driver = otherDriver(locator.page());
  if (driver) return driver.pressHoldingFocus(locator);
  await webLocator(locator).evaluate((el) => (el as HTMLElement).click());
}

/** Marks the DOM node, to prove later that it was not rebuilt. */
export async function stampNode(locator: UiLocator, name: string, value: string): Promise<void> {
  await webLocator(locator).evaluate((el, [key, val]) => el.setAttribute(key, val), [
    name,
    value,
  ] as const);
}

/** A synthetic paste of `text`, which a key chord cannot do without a clipboard grant. Another
 * driver types into the focused target. */
export async function pasteText(target: UiLocator, text: string): Promise<void> {
  if (otherDriver(target.page())) return target.page().keyboard.insertText(text);
  await webLocator(target).evaluate((el, value) => {
    const data = new DataTransfer();
    data.setData('text/plain', value);
    el.dispatchEvent(
      new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true }),
    );
  }, text);
}

/** Whether the topmost element at a viewport point is inside `[data-testid=testid]`. */
export async function insideAt(
  page: UiPage,
  x: number,
  y: number,
  testid: string,
): Promise<boolean> {
  const driver = otherDriver(page);
  if (driver) return driver.insideAt(page.locator(`[data-testid="${testid}"]`), x, y);
  return webPage(page).evaluate(
    ([px, py, id]) =>
      !!document.elementFromPoint(px as number, py as number)?.closest(`[data-testid="${id}"]`),
    [x, y, testid] as const,
  );
}

export const parentElement = (locator: UiLocator): UiLocator =>
  webLocator(locator).locator('xpath=..');

/** The nearest ancestor carrying a class the app sets for layout only. */
export const ancestorByClass = (locator: UiLocator, name: string): UiLocator =>
  webLocator(locator).locator(`xpath=ancestor::*[contains(@class,"${name}")][1]`);

export const screenshot = (target: UiPage | UiLocator, options?: object): Promise<Buffer> =>
  ('mouse' in target ? webPage(target) : webLocator(target)).screenshot(options as never);

/** A picture for whoever reads the test output; nothing is claimed about it. */
export async function debugShot(target: UiPage | UiLocator, path: string): Promise<void> {
  const page = 'mouse' in target ? target : target.page();
  await onWeb(page, () => screenshot(target, { path }));
}

/** One synthetic event on the element, without the pointer events a real gesture sends first. */
export async function dispatchDomEvent(locator: UiLocator, type: string): Promise<void> {
  await webLocator(locator).dispatchEvent(type);
}

/** Whether the line under a pane's divider is drawn. The web's handle draws it as its own
 * `box-shadow`; the other driver's pane keeps it as its bottom border. */
export async function dividerDrawn(divider: UiLocator, pane: UiLocator): Promise<boolean> {
  if (otherDriver(divider.page())) return (await style(pane, 'border-bottom-width')) !== '0px';
  return (await style(divider, 'box-shadow')) !== 'none';
}

/** A tree row's file icon: a named mark on GPUI, a mask image on the web. */
export const fileIcon = (page: UiPage, row: UiLocator, iconPart: string) =>
  otherDriver(page)
    ? { icon: row.locator(`${iconPart} [data-file-icon]`), drawnBy: 'data-file-icon' }
    : { icon: row.locator(`${iconPart}[style*="mask-image"]`), drawnBy: 'style' };

// What the classes of a control express, read off a GPUI mark. Width is the label's.
const LOOK = [
  'color',
  'background-color',
  'border-color',
  'border-radius',
  'height',
  'opacity',
  'font-size',
  'font-weight',
];

/** The class list on the web, the painted look on GPUI: equal values mean styled alike. */
export const classList = (page: UiPage, target: UiLocator): Promise<string | null> =>
  otherDriver(page)
    ? Promise.all(LOOK.map(async (name) => `${name}:${await style(target, name)}`)).then((look) =>
        look.join(';'),
      )
    : target.getAttribute('class');
