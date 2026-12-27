/** The driver-neutral surface the UI specs speak. Playwright's `Page` and `Locator` satisfy it
 * unwrapped (`surfaceTypecheck.ts`); the GPUI driver implements it. Method syntax on purpose: it
 * keeps that assignability. No `evaluate`, `route`, `waitForTimeout` or CDP here. */
import type { Locator, Page, expect as playwrightExpect } from '@playwright/test';

export type Opts<T extends (...args: never[]) => unknown, I extends number = 0> = Parameters<T>[I];

export interface UiBox {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface UiSize {
  width: number;
  height: number;
}

export interface UiLocatorFilter {
  has?: UiLocator;
  hasNot?: UiLocator;
  hasText?: string | RegExp;
  hasNotText?: string | RegExp;
  visible?: boolean;
}

export type UiLocatorOptions = Omit<UiLocatorFilter, 'visible'>;

interface UiFinders {
  locator(selector: string | UiLocator, options?: UiLocatorOptions): UiLocator;
  getByTestId(testId: Opts<Page['getByTestId']>): UiLocator;
  getByRole(role: Opts<Page['getByRole']>, options?: Opts<Page['getByRole'], 1>): UiLocator;
  getByText(text: Opts<Page['getByText']>, options?: Opts<Page['getByText'], 1>): UiLocator;
  getByLabel(text: Opts<Page['getByLabel']>, options?: Opts<Page['getByLabel'], 1>): UiLocator;
  getByPlaceholder(
    text: Opts<Page['getByPlaceholder']>,
    options?: Opts<Page['getByPlaceholder'], 1>,
  ): UiLocator;
  getByTitle(text: Opts<Page['getByTitle']>, options?: Opts<Page['getByTitle'], 1>): UiLocator;
}

export interface UiLocator extends UiFinders {
  page(): UiPage;
  filter(options?: UiLocatorFilter): UiLocator;
  and(locator: UiLocator): UiLocator;
  or(locator: UiLocator): UiLocator;
  nth(index: number): UiLocator;
  first(): UiLocator;
  last(): UiLocator;
  all(): Promise<UiLocator[]>;

  click(options?: Opts<Locator['click']>): Promise<void>;
  dblclick(options?: Opts<Locator['dblclick']>): Promise<void>;
  hover(options?: Opts<Locator['hover']>): Promise<void>;
  fill(value: string, options?: Opts<Locator['fill'], 1>): Promise<void>;
  clear(options?: Opts<Locator['clear']>): Promise<void>;
  press(key: string, options?: Opts<Locator['press'], 1>): Promise<void>;
  type(text: string, options?: Opts<Locator['type'], 1>): Promise<void>;
  pressSequentially(text: string, options?: Opts<Locator['pressSequentially'], 1>): Promise<void>;
  focus(options?: Opts<Locator['focus']>): Promise<void>;
  blur(options?: Opts<Locator['blur']>): Promise<void>;
  check(options?: Opts<Locator['check']>): Promise<void>;
  uncheck(options?: Opts<Locator['uncheck']>): Promise<void>;
  selectOption(
    values: Opts<Locator['selectOption']>,
    options?: Opts<Locator['selectOption'], 1>,
  ): Promise<string[]>;
  selectText(options?: Opts<Locator['selectText']>): Promise<void>;
  dragTo(target: UiLocator, options?: Opts<Locator['dragTo'], 1>): Promise<void>;
  scrollIntoViewIfNeeded(options?: Opts<Locator['scrollIntoViewIfNeeded']>): Promise<void>;
  waitFor(options?: Opts<Locator['waitFor']>): Promise<void>;

  count(): Promise<number>;
  innerText(options?: Opts<Locator['innerText']>): Promise<string>;
  textContent(options?: Opts<Locator['textContent']>): Promise<string | null>;
  allInnerTexts(): Promise<string[]>;
  allTextContents(): Promise<string[]>;
  inputValue(options?: Opts<Locator['inputValue']>): Promise<string>;
  getAttribute(name: string, options?: Opts<Locator['getAttribute'], 1>): Promise<string | null>;
  boundingBox(options?: Opts<Locator['boundingBox']>): Promise<UiBox | null>;
  isVisible(): Promise<boolean>;
  isHidden(): Promise<boolean>;
  isEnabled(options?: Opts<Locator['isEnabled']>): Promise<boolean>;
  isDisabled(options?: Opts<Locator['isDisabled']>): Promise<boolean>;
  isChecked(options?: Opts<Locator['isChecked']>): Promise<boolean>;
}

interface UiMouse {
  move(x: number, y: number, options?: Opts<Page['mouse']['move'], 2>): Promise<void>;
  down(options?: Opts<Page['mouse']['down']>): Promise<void>;
  up(options?: Opts<Page['mouse']['up']>): Promise<void>;
  click(x: number, y: number, options?: Opts<Page['mouse']['click'], 2>): Promise<void>;
  dblclick(x: number, y: number, options?: Opts<Page['mouse']['dblclick'], 2>): Promise<void>;
  wheel(deltaX: number, deltaY: number): Promise<void>;
}

interface UiKeyboard {
  press(key: string, options?: Opts<Page['keyboard']['press'], 1>): Promise<void>;
  type(text: string, options?: Opts<Page['keyboard']['type'], 1>): Promise<void>;
  down(key: string): Promise<void>;
  up(key: string): Promise<void>;
  insertText(text: string): Promise<void>;
}

interface UiClock {
  install(options?: Opts<Page['clock']['install']>): Promise<void>;
  runFor(ticks: number | string): Promise<void>;
  fastForward(ticks: number | string): Promise<void>;
  pauseAt(time: number | string | Date): Promise<void>;
  resume(): Promise<void>;
  setFixedTime(time: number | string | Date): Promise<void>;
  setSystemTime(time: number | string | Date): Promise<void>;
}

export interface UiConsoleMessage {
  type(): string;
  text(): string;
}

export interface UiPage extends UiFinders {
  readonly mouse: UiMouse;
  readonly keyboard: UiKeyboard;
  readonly clock: UiClock;

  click(selector: string, options?: Opts<Page['click'], 1>): Promise<void>;
  fill(selector: string, value: string, options?: Opts<Page['fill'], 2>): Promise<void>;
  press(selector: string, key: string, options?: Opts<Page['press'], 2>): Promise<void>;
  selectOption(selector: string, values: Opts<Page['selectOption'], 1>): Promise<string[]>;
  waitForSelector(selector: string, options?: Opts<Page['waitForSelector'], 1>): Promise<unknown>;
  goto(url: string): Promise<unknown>;
  reload(): Promise<unknown>;
  setViewportSize(size: UiSize): Promise<void>;
  viewportSize(): UiSize | null;
  emulateMedia(options?: { reducedMotion?: 'reduce' | 'no-preference' | null }): Promise<void>;
  on(event: 'console', listener: (message: UiConsoleMessage) => unknown): unknown;
  on(event: 'pageerror', listener: (error: Error) => unknown): unknown;
}

type PwMatchers<T> = ReturnType<typeof playwrightExpect<T>>;

type LocatorMatcher =
  | 'toBeAttached'
  | 'toBeChecked'
  | 'toBeDisabled'
  | 'toBeEmpty'
  | 'toBeEnabled'
  | 'toBeFocused'
  | 'toBeHidden'
  | 'toBeInViewport'
  | 'toBeVisible'
  | 'toContainClass'
  | 'toContainText'
  | 'toHaveAccessibleDescription'
  | 'toHaveAccessibleName'
  | 'toHaveRole'
  | 'toHaveAttribute'
  | 'toHaveCSS'
  | 'toHaveClass'
  | 'toHaveCount'
  | 'toHaveJSProperty'
  | 'toHaveText'
  | 'toHaveValue';

type UiLocatorAssertions = Pick<PwMatchers<Locator>, LocatorMatcher> & {
  readonly not: UiLocatorAssertions;
};

type MessageOrOptions = string | { message?: string };

export interface UiExpect {
  <T = unknown>(
    actual: T,
    messageOrOptions?: MessageOrOptions,
  ): 0 extends 1 & T
    ? PwMatchers<T>
    : [T] extends [UiLocator]
      ? UiLocatorAssertions
      : PwMatchers<T>;
  soft: UiExpect;
  configure(configuration: { message?: string; timeout?: number; soft?: boolean }): UiExpect;
  poll: typeof playwrightExpect.poll;
  not: typeof playwrightExpect.not;
  any: typeof playwrightExpect.any;
  anything: typeof playwrightExpect.anything;
  arrayContaining: typeof playwrightExpect.arrayContaining;
  closeTo: typeof playwrightExpect.closeTo;
  objectContaining: typeof playwrightExpect.objectContaining;
  stringContaining: typeof playwrightExpect.stringContaining;
  stringMatching: typeof playwrightExpect.stringMatching;
}
