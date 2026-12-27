/** Reads and waits the surface cannot express as a locator member. Free functions, each goes to the
 * driver registered for its page. */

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
  /** Channels a call asked for that nothing answers. */
  misses: string[];
  /** Logged errors and panics. */
  errors: string[];
  /** Text the screen laid out that no mark recorded. */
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

const drivers = new WeakMap<UiPage, UiDriverOps>();
const matchers = new WeakMap<UiPage, CallMatcher[]>();

export function registerDriver(page: UiPage, ops: UiDriverOps): void {
  drivers.set(page, ops);
}

/** False for a page no test host drives: the phone app's, in a real browser. */
export const hasDriver = (page: UiPage): boolean => drivers.has(page);

export function driverOf(page: UiPage): UiDriverOps {
  const driver = drivers.get(page);
  if (!driver) throw new Error('this page has no UI driver');
  return driver;
}

/** Keeps each matcher of a page, for its call trace and report. */
export function registerMatcher(page: UiPage, matcher: CallMatcher): void {
  matchers.set(page, [...(matchers.get(page) ?? []), matcher]);
}

export const matchersOf = (page: UiPage): readonly CallMatcher[] => matchers.get(page) ?? [];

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

/** What the app made and still holds: see `UiDriverOps.retention`. */
export const retention = (page: UiPage): Promise<Record<string, number>> =>
  driverOf(page).retention();

/** Without `ms`: until no call is unanswered and the screen caught up. With `ms`: that much time
 * passes, only for a claim that nothing happens in it. */
export const settle = (page: UiPage, reason: string, ms?: number): Promise<void> =>
  driverOf(page).settle(page, reason, ms);

/** Runs a function where the page's in-page mocks live, the driver's own realm. For support
 * helpers that read or drive a mock. */
export function inMockPage<R>(page: UiPage, run: () => R | Promise<R>): Promise<R>;
export function inMockPage<A, R>(page: UiPage, run: (arg: A) => R | Promise<R>, arg: A): Promise<R>;
export function inMockPage<A, R>(
  page: UiPage,
  run: (arg: A) => R | Promise<R>,
  arg?: A,
): Promise<R> {
  return driverOf(page).inMockPage(run, arg as A);
}

/** Loads a script into that realm before the app starts. */
export const addMockScript = <A>(
  page: UiPage,
  run: ((arg: A) => void) | string,
  arg?: A,
): Promise<void> => driverOf(page).addMockScript(run, arg);

export async function presetStorage(
  page: UiPage,
  entries: Readonly<Record<string, string>>,
): Promise<void> {
  driverOf(page).presetStorage(entries);
}

/** A local-storage entry as the app sees it. */
export const storedItem = (page: UiPage, key: string): Promise<string | null> =>
  driverOf(page).storedItem(key);

/** Drains what went wrong since the last call. */
export const report = (page: UiPage): Promise<UiReport> => driverOf(page).report();
