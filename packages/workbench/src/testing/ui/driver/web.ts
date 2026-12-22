/** Reads and waits the surface cannot express as a locator member. Free functions, so Playwright's
 * objects stay unwrapped; each looks up the driver of its page and defaults to Playwright's. */
import type { Locator, Page } from '@playwright/test';
import type { UiLocator, UiPage } from './surface';

export interface UiScrollState {
  left: number;
  top: number;
  width: number;
  height: number;
  clientWidth: number;
  clientHeight: number;
}

export interface UiDriverOps {
  style(locator: UiLocator, property: string): Promise<string>;
  scrollRead(locator: UiLocator): Promise<UiScrollState>;
  scrollTo(locator: UiLocator, to: { left?: number; top?: number }): Promise<void>;
  clipboardRead(page: UiPage): Promise<string>;
  clipboardWrite(page: UiPage, text: string): Promise<void>;
  settle(page: UiPage, reason: string, ms?: number): Promise<void>;
}

const drivers = new WeakMap<UiPage, UiDriverOps>();
const pendingCalls = new WeakMap<UiPage, () => Promise<void>>();

/** For a driver other than Playwright's. */
export function registerDriver(page: UiPage, ops: UiDriverOps): void {
  drivers.set(page, ops);
}

/** For the web call carrier: `idle` resolves once the matcher holds no unanswered, unheld call. */
export function registerPendingCalls(page: UiPage, idle: () => Promise<void>): void {
  pendingCalls.set(page, idle);
}

const asLocator = (locator: UiLocator): Locator => locator as Locator;
const asPage = (page: UiPage): Page => page as Page;

const webDriver: UiDriverOps = {
  style: (locator, property) =>
    asLocator(locator).evaluate(
      (el, name) => getComputedStyle(el).getPropertyValue(name),
      property,
    ),
  scrollRead: (locator) =>
    asLocator(locator).evaluate((el) => ({
      left: el.scrollLeft,
      top: el.scrollTop,
      width: el.scrollWidth,
      height: el.scrollHeight,
      clientWidth: el.clientWidth,
      clientHeight: el.clientHeight,
    })),
  scrollTo: (locator, to) =>
    asLocator(locator).evaluate((el, { left, top }) => {
      if (left !== undefined) el.scrollLeft = left;
      if (top !== undefined) el.scrollTop = top;
    }, to),
  // A clipboard spy (`__clipboard`) wins: WebKit refuses an ungestured `readText()`.
  clipboardRead: (page) =>
    asPage(page).evaluate(() => {
      const spy = (window as unknown as { __clipboard?: string[] }).__clipboard;
      return spy ? (spy.at(-1) ?? '') : navigator.clipboard.readText();
    }),
  clipboardWrite: (page, text) =>
    asPage(page).evaluate((value) => navigator.clipboard.writeText(value), text),
  async settle(page, _reason, ms) {
    if (ms !== undefined) {
      await asPage(page).waitForTimeout(ms);
      return;
    }
    await pendingCalls.get(page)?.();
    await asPage(page).evaluate(
      () =>
        new Promise<void>((done) =>
          requestAnimationFrame(() => requestAnimationFrame(() => done())),
        ),
    );
  },
};

const driverOf = (page: UiPage): UiDriverOps => drivers.get(page) ?? webDriver;

/** The computed value of a CSS property of the one element `locator` finds. */
export const style = (locator: UiLocator, property: string): Promise<string> =>
  driverOf(locator.page()).style(locator, property);

export function scroll(locator: UiLocator): {
  read(): Promise<UiScrollState>;
  to(to: { left?: number; top?: number }): Promise<void>;
} {
  const driver = driverOf(locator.page());
  return {
    read: () => driver.scrollRead(locator),
    to: (to) => driver.scrollTo(locator, to),
  };
}

export const clipboard = {
  read: (page: UiPage): Promise<string> => driverOf(page).clipboardRead(page),
  write: (page: UiPage, text: string): Promise<void> => driverOf(page).clipboardWrite(page, text),
};

/** Without `ms`: until no call is unanswered and the screen caught up. With `ms`: that much time
 * passes, only for a claim that nothing happens in it. */
export const settle = (page: UiPage, reason: string, ms?: number): Promise<void> =>
  driverOf(page).settle(page, reason, ms);

/** Runs browser-only set-up of a support helper; does nothing on another driver. */
export async function onWeb(page: UiPage, run: (page: Page) => Promise<unknown>): Promise<void> {
  if (!drivers.has(page)) await run(asPage(page));
}

/** The Playwright page, for suites that are web by nature. */
export function webPage(page: UiPage): Page {
  if (drivers.has(page)) throw new Error('webPage: this page has no browser behind it');
  return asPage(page);
}
