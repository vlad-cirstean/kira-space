/** Reads and waits the surface cannot express as a locator member. Free functions, so Playwright's
 * objects stay unwrapped; each looks up the driver of its page and defaults to Playwright's. */

import type { Locator, Page } from '@playwright/test';
import type { CallAnswer, CallMatcher } from './calls.ts';
import type { MarkNode } from './host.ts';
import type { UiLocator, UiPage } from './surface';

export interface UiScrollState {
  left: number;
  top: number;
  width: number;
  height: number;
  clientWidth: number;
  clientHeight: number;
}

/** What a driver saw go wrong since the last read. */
export interface UiReport {
  driver: 'web' | 'gpui';
  /** Channels a call asked for that nothing answers. */
  misses: string[];
  /** Logged errors and panics. */
  errors: string[];
  /** Text the screen laid out that no mark recorded; always empty on web. */
  rawText: string[];
}

export interface UiDriverOps {
  style(locator: UiLocator, property: string): Promise<string>;
  scrollRead(locator: UiLocator): Promise<UiScrollState>;
  scrollTo(locator: UiLocator, to: { left?: number; top?: number }): Promise<void>;
  /** The middle of the first `word` drawn inside `locator`, in window coordinates. */
  wordPoint(locator: UiLocator, word: string): Promise<{ x: number; y: number } | null>;
  clipboardRead(page: UiPage): Promise<string>;
  clipboardWrite(page: UiPage, text: string): Promise<void>;
  blurFocused(page: UiPage): Promise<void>;
  /** The text the pointer has selected, as copy would take it. */
  selectedText(page: UiPage): Promise<string>;
  /** Whether the pointer at the point is on something `locator` holds; its own box passes it on. */
  insideAt(locator: UiLocator, x: number, y: number): Promise<boolean>;
  /** Leaves the app's window for another one, or comes back. */
  windowActive(active: boolean): Promise<void>;
  /** A click that leaves the focus where it is. */
  pressHoldingFocus(locator: UiLocator): Promise<void>;
  /** Forgets what was copied, so a later read shows only a later copy. */
  clipboardReset(): Promise<void>;
  /** `Date.now()` as the app sees it. */
  now(): Promise<number>;
  /** The longest the app took to answer one request since `reset`: its thread answers them in
   * turn, so this is its longest stall. */
  stalls: { reset(): void; longestMs(): number };
  /** Switches the app to the pseudo-locale. */
  pseudoLocale(): Promise<void>;
  /** Keeps work the app moves off its UI thread from starting, so a pending state stays. */
  holdWork(page: UiPage): Promise<void>;
  /** The drawn subtree of `locator`, or of the whole window, for a driver whose app has no DOM
   * to walk. */
  markTree(locator: UiLocator | null): Promise<MarkNode>;
  /** Counts, by type, what the app made since it started and still holds. Only an app that tracks
   * its objects answers. */
  retention(): Promise<Record<string, number>>;
  /** How often the app's window has drawn; only an app that counts its frames answers. */
  draws(): Promise<number>;
  /** Writes a PNG of the window; only in a look run. */
  screenshot(path: string): Promise<void>;
  settle(page: UiPage, reason: string, ms?: number): Promise<void>;
  /** Runs `run` where the in-page mocks of this page live. `run` sees only its argument and the
   * globals there. */
  inMockPage<A, R>(run: (arg: A) => R | Promise<R>, arg: A): Promise<R>;
  /** Loads `run` there before the app starts; a function or a source text. */
  addMockScript<A>(run: ((arg: A) => void) | string, arg?: A): Promise<void>;
  /** Local-storage entries the app starts with. */
  presetStorage(entries: Readonly<Record<string, string>>): void;
  /** A local-storage entry as the app holds it now. */
  storedItem(key: string): Promise<string | null>;
  /** Every local-storage entry, for a driver whose app has no page to read them from. */
  storedItems(): Promise<Record<string, string>>;
  /** The call carrier: answers the app's backend calls from `matcher`. */
  serveCalls(matcher: CallMatcher, fqnToChannel: Readonly<Record<string, string>>): void;
  /** Answers every bound call whose method name starts with `prefix`, ahead of the matcher. */
  serveService(prefix: string, answer: ServiceAnswer): void;
  emit(name: string, data: unknown): Promise<void>;
  listenerReady(name: string): Promise<void>;
  report(): Promise<UiReport>;
}

/** The answer to one method of a served service, named without the prefix. */
export type ServiceAnswer = (method: string, args: unknown) => Promise<CallAnswer>;

/** What Playwright's pages need no registration for. */
type WebOps = Pick<
  UiDriverOps,
  | 'style'
  | 'scrollRead'
  | 'scrollTo'
  | 'wordPoint'
  | 'clipboardRead'
  | 'clipboardWrite'
  | 'blurFocused'
  | 'selectedText'
  | 'holdWork'
  | 'settle'
>;

const drivers = new WeakMap<UiPage, UiDriverOps>();
const pendingCalls = new WeakMap<UiPage, () => Promise<void>>();
const matchers = new WeakMap<UiPage, CallMatcher[]>();
const webErrors = new WeakMap<UiPage, string[]>();

/** For a driver other than Playwright's. */
export function registerDriver(page: UiPage, ops: UiDriverOps): void {
  drivers.set(page, ops);
}

/** For the web call carrier: `idle` resolves once the matcher holds no unanswered, unheld call. */
export function registerPendingCalls(page: UiPage, idle: () => Promise<void>): void {
  pendingCalls.set(page, idle);
}

/** The driver of a page that is not Playwright's. */
export const otherDriver = (page: UiPage): UiDriverOps | undefined => drivers.get(page);

/** Keeps each matcher of a page, for its call trace and report. */
export function registerMatcher(page: UiPage, matcher: CallMatcher): void {
  matchers.set(page, [...(matchers.get(page) ?? []), matcher]);
}

export const matchersOf = (page: UiPage): readonly CallMatcher[] => matchers.get(page) ?? [];

/** For the web fixtures: the console errors of `page`, for `report`. */
export function registerWebErrors(page: UiPage, errors: string[]): void {
  webErrors.set(page, errors);
}

const asLocator = (locator: UiLocator): Locator => locator as Locator;
const asPage = (page: UiPage): Page => page as Page;

const webDriver: WebOps = {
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
  wordPoint: (locator, word) =>
    asLocator(locator).evaluate((el, w) => {
      const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
      for (let node = walker.nextNode(); node; node = walker.nextNode()) {
        const idx = (node.textContent ?? '').indexOf(w);
        if (idx >= 0) {
          const range = document.createRange();
          range.setStart(node, idx);
          range.setEnd(node, idx + w.length);
          const rect = range.getBoundingClientRect();
          return { x: rect.x + rect.width / 2, y: rect.y + rect.height / 2 };
        }
      }
      return null;
    }, word),
  // A clipboard spy (`__clipboard`) wins: WebKit refuses an ungestured `readText()`.
  clipboardRead: (page) =>
    asPage(page).evaluate(() => {
      const spy = (window as unknown as { __clipboard?: string[] }).__clipboard;
      return spy ? (spy.at(-1) ?? '') : navigator.clipboard.readText();
    }),
  clipboardWrite: (page, text) =>
    asPage(page).evaluate((value) => navigator.clipboard.writeText(value), text),
  blurFocused: (page) =>
    asPage(page).evaluate(() => (document.activeElement as HTMLElement | null)?.blur()),
  selectedText: (page) => asPage(page).evaluate(() => window.getSelection()?.toString() ?? ''),
  // A web worker runs apart from the page and takes its own time over a large input.
  holdWork: async () => {},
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

const driverOf = (page: UiPage): WebOps => drivers.get(page) ?? webDriver;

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

export const wordPoint = (
  locator: UiLocator,
  word: string,
): Promise<{ x: number; y: number } | null> => driverOf(locator.page()).wordPoint(locator, word);

export const clipboard = {
  read: (page: UiPage): Promise<string> => driverOf(page).clipboardRead(page),
  write: (page: UiPage, text: string): Promise<void> => driverOf(page).clipboardWrite(page, text),
};

/** Takes the focus from whatever holds it, for an editor whose focused node a spec cannot name. */
export const blurFocused = (page: UiPage): Promise<void> => driverOf(page).blurFocused(page);

export const selectedText = (page: UiPage): Promise<string> => driverOf(page).selectedText(page);

/** Before an action whose pending state the spec asserts: see `UiDriverOps.holdWork`. */
export const holdWork = (page: UiPage): Promise<void> => driverOf(page).holdWork(page);

/** The GPUI half of a retained-memory claim; the web reads its own page stores. */
export function retention(page: UiPage): Promise<Record<string, number>> {
  const driver = drivers.get(page);
  if (!driver) throw new Error('retention: only the GPUI driver tracks what the app holds');
  return driver.retention();
}

/** Without `ms`: until no call is unanswered and the screen caught up. With `ms`: that much time
 * passes, only for a claim that nothing happens in it. */
export const settle = (page: UiPage, reason: string, ms?: number): Promise<void> =>
  driverOf(page).settle(page, reason, ms);

/** Runs a function where the page's in-page mocks live: the browser page, or the driver's own
 * realm. For support helpers that read or drive a mock. */
export function inMockPage<R>(page: UiPage, run: () => R | Promise<R>): Promise<R>;
export function inMockPage<A, R>(page: UiPage, run: (arg: A) => R | Promise<R>, arg: A): Promise<R>;
export function inMockPage<A, R>(
  page: UiPage,
  run: (arg: A) => R | Promise<R>,
  arg?: A,
): Promise<R> {
  const driver = drivers.get(page);
  if (driver) return driver.inMockPage(run, arg as A);
  return asPage(page).evaluate(run as never, arg as never) as Promise<R>;
}

/** `page.addInitScript`, on either driver. */
export async function addMockScript<A>(
  page: UiPage,
  run: ((arg: A) => void) | string,
  arg?: A,
): Promise<void> {
  const driver = drivers.get(page);
  if (driver) await driver.addMockScript(run, arg);
  else await asPage(page).addInitScript(run as never, arg as never);
}

export async function presetStorage(
  page: UiPage,
  entries: Readonly<Record<string, string>>,
): Promise<void> {
  const driver = drivers.get(page);
  if (driver) {
    driver.presetStorage(entries);
    return;
  }
  await asPage(page).addInitScript((all: Record<string, string>) => {
    for (const [key, value] of Object.entries(all)) localStorage.setItem(key, value);
  }, entries);
}

/** A local-storage entry as the app sees it, on either driver. */
export async function storedItem(page: UiPage, key: string): Promise<string | null> {
  const driver = drivers.get(page);
  if (driver) return driver.storedItem(key);
  return asPage(page).evaluate((name) => localStorage.getItem(name), key);
}

/** Drains what went wrong since the last call, on either driver. */
export async function report(page: UiPage): Promise<UiReport> {
  const driver = drivers.get(page);
  if (driver) return driver.report();
  const misses = matchersOf(page).flatMap((matcher) => matcher.misses().splice(0));
  return {
    driver: 'web',
    misses: misses.map((miss) => miss.channel),
    errors: webErrors.get(page)?.splice(0) ?? [],
    rawText: [],
  };
}

/** Runs browser-only set-up of a support helper; does nothing on another driver. */
export async function onWeb(page: UiPage, run: (page: Page) => Promise<unknown>): Promise<void> {
  if (!drivers.has(page)) await run(asPage(page));
}

/** The Playwright page, for suites that are web by nature. */
export function webPage(page: UiPage): Page {
  if (drivers.has(page)) throw new Error('webPage: this page has no browser behind it');
  return asPage(page);
}
