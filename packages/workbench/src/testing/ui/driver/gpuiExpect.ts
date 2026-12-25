/** Playwright's `expect` with the locator matchers answered from the mark tree. A failing check
 * jumps to the next timer and checks again, so it costs no real time; a matcher with no meaning on
 * marks throws, which also fails it under `not`. */
import { expect as playwrightExpect } from '@playwright/test';
import type { UiExpect } from '@workbench/testing/ui/driver/api';
import { selectAll } from 'css-select';
import { CLIPPED, type GpuiLocator, type GpuiSession } from './gpui.ts';
import type { MarkNode } from './host.ts';
import {
  checkOptions,
  innerText,
  isMarkAttribute,
  isVisibleMark,
  normalize,
  textContent,
  visibilityOf,
} from './selectors.ts';
import { checkStyleProperty, styleOf } from './style.ts';

const POLL_TIMEOUT = 5_000;
const TO_PASS_TIMEOUT = 60_000;

let session: GpuiSession | undefined;

/** The session `expect.poll` and `toPass` pass time in: one test at a time per worker. */
export function useGpuiSession(next: GpuiSession): void {
  session = next;
}

interface MatcherState {
  isNot: boolean;
  timeout: number;
}

interface Verdict {
  holds: boolean;
  received: unknown;
}

interface MatchOptions {
  timeout?: number;
}

interface TextOptions extends MatchOptions {
  ignoreCase?: boolean;
  useInnerText?: boolean;
}

type Expected = string | RegExp;

const shown = (value: unknown): string =>
  value instanceof RegExp ? String(value) : (JSON.stringify(value) ?? 'undefined');

/** Checks until the verdict is the wanted one. */
async function assert(
  state: MatcherState,
  name: string,
  locator: GpuiLocator,
  expected: unknown,
  options: MatchOptions | undefined,
  check: () => Verdict,
): Promise<{ pass: boolean; message: () => string; name: string }> {
  const result = await locator.session.until(() => {
    const verdict = check();
    return { ok: verdict.holds !== state.isNot, ...verdict };
  }, options?.timeout ?? state.timeout);
  // Built only when asked for: the tree excerpt costs more than the check it explains.
  const message = (): string =>
    locator.describeMiss(
      `expect(locator).${state.isNot ? 'not.' : ''}${name} failed\n` +
        `Expected: ${shown(expected)}\nReceived: ${shown(result.received)}`,
    ).message;
  return { pass: result.holds, message, name };
}

/** A visibility claim. A clipped element fails it in both directions: the browser counts it
 * visible, the content mask does not show it. */
function visibility(
  state: MatcherState,
  name: string,
  locator: GpuiLocator,
  visible: boolean,
  options: MatchOptions | undefined,
) {
  return assert(state, name, locator, visible ? 'visible' : 'hidden', options, () => {
    const found = locator.single();
    const actual = found ? visibilityOf(found.mark) : 'hidden';
    if (actual === 'clipped') return { holds: state.isNot, received: CLIPPED };
    return { holds: (actual === 'visible') === visible, received: found ? actual : 'no element' };
  });
}

/** One element's matcher; with no element it fails in both directions, as Playwright's does. */
function onMark(
  state: MatcherState,
  name: string,
  locator: GpuiLocator,
  expected: unknown,
  options: MatchOptions | undefined,
  check: (mark: MarkNode) => Verdict,
) {
  return assert(state, name, locator, expected, options, () => {
    const found = locator.single();
    return found ? check(found.mark) : { holds: state.isNot, received: 'no element' };
  });
}

function textIs(
  actual: string,
  wanted: Expected,
  contains: boolean,
  ignoreCase?: boolean,
): boolean {
  const text = normalize(actual);
  if (wanted instanceof RegExp) {
    wanted.lastIndex = 0;
    const flags = ignoreCase && !wanted.flags.includes('i') ? `${wanted.flags}i` : wanted.flags;
    return new RegExp(wanted.source, flags).test(text);
  }
  const fold = (value: string): string => (ignoreCase ? value.toLowerCase() : value);
  const found = fold(text);
  const want = fold(normalize(wanted));
  return contains ? found.includes(want) : found === want;
}

/** `toHaveText` and `toContainText`: one value is about the one element, a list about all of them,
 * in order. */
function textMatcher(
  state: MatcherState,
  name: string,
  locator: GpuiLocator,
  expected: Expected | Expected[],
  options: TextOptions | undefined,
  contains: boolean,
) {
  const read = options?.useInnerText ? innerText : textContent;
  if (!Array.isArray(expected)) {
    return onMark(state, name, locator, expected, options, (mark) => {
      const text = read(mark);
      return { holds: textIs(text, expected, contains, options?.ignoreCase), received: text };
    });
  }
  return assert(state, name, locator, expected, options, () => {
    const texts = locator.matches().map((found) => read(found.mark));
    let at = 0;
    const inOrder = expected.every((wanted) => {
      while (at < texts.length) {
        if (textIs(texts[at++], wanted, contains, options?.ignoreCase)) return true;
      }
      return false;
    });
    return { holds: inOrder && (contains || texts.length === expected.length), received: texts };
  });
}

function flag(
  name: string,
  read: (mark: MarkNode) => boolean,
  option: 'enabled' | 'checked' | 'editable' | null,
) {
  return function (this: MatcherState, locator: GpuiLocator, options?: MatchOptions & object) {
    const wanted = (option && (options as Record<string, unknown> | undefined)?.[option]) ?? true;
    return onMark(this, name, locator, wanted, options, (mark) => ({
      holds: read(mark) === wanted,
      received: read(mark),
    }));
  };
}

const unsupported = (name: string, why: string) => (): never => {
  throw new Error(`${name} has no meaning on GPUI marks: ${why}`);
};

const matchers = {
  toBeAttached(
    this: MatcherState,
    locator: GpuiLocator,
    options?: MatchOptions & { attached?: boolean },
  ) {
    const wanted = options?.attached ?? true;
    return assert(this, 'toBeAttached', locator, wanted, options, () => {
      const attached = !!locator.single();
      return { holds: attached === wanted, received: attached };
    });
  },
  toBeVisible(
    this: MatcherState,
    locator: GpuiLocator,
    options?: MatchOptions & { visible?: boolean },
  ) {
    checkOptions('toBeVisible', options ?? {}, ['timeout', 'visible']);
    return visibility(this, 'toBeVisible', locator, options?.visible ?? true, options);
  },
  toBeHidden(this: MatcherState, locator: GpuiLocator, options?: MatchOptions) {
    checkOptions('toBeHidden', options ?? {}, ['timeout']);
    return visibility(this, 'toBeHidden', locator, false, options);
  },
  toBeInViewport(this: MatcherState, locator: GpuiLocator, options?: MatchOptions) {
    checkOptions('toBeInViewport', options ?? {}, ['timeout']);
    return onMark(this, 'toBeInViewport', locator, 'in viewport', options, (mark) => ({
      holds: isVisibleMark(mark),
      received: mark.clip,
    }));
  },
  toBeEnabled: flag('toBeEnabled', (mark) => !mark.disabled, 'enabled'),
  toBeDisabled: flag('toBeDisabled', (mark) => !!mark.disabled, null),
  toBeChecked: flag('toBeChecked', (mark) => mark.checked === 'true', 'checked'),
  toBeFocused: flag('toBeFocused', (mark) => !!mark.focused, null),
  toBeEmpty: flag(
    'toBeEmpty',
    (mark) => (mark.value === undefined ? !normalize(textContent(mark)) : mark.value === ''),
    null,
  ),
  toHaveCount(this: MatcherState, locator: GpuiLocator, count: number, options?: MatchOptions) {
    return assert(this, 'toHaveCount', locator, count, options, () => {
      const found = locator.matches().length;
      return { holds: found === count, received: found };
    });
  },
  toHaveText(
    this: MatcherState,
    locator: GpuiLocator,
    expected: Expected | Expected[],
    options?: TextOptions,
  ) {
    return textMatcher(this, 'toHaveText', locator, expected, options, false);
  },
  toContainText(
    this: MatcherState,
    locator: GpuiLocator,
    expected: Expected | Expected[],
    options?: TextOptions,
  ) {
    return textMatcher(this, 'toContainText', locator, expected, options, true);
  },
  toHaveValue(this: MatcherState, locator: GpuiLocator, value: Expected, options?: MatchOptions) {
    return onMark(this, 'toHaveValue', locator, value, options, (mark) => {
      if (mark.value === undefined) throw new Error(`${locator} has no value: not an input`);
      const holds = value instanceof RegExp ? value.test(mark.value) : mark.value === value;
      return { holds, received: mark.value };
    });
  },
  toHaveAttribute(
    this: MatcherState,
    locator: GpuiLocator,
    name: string,
    value?: Expected | MatchOptions,
    options?: MatchOptions,
  ) {
    if (!isMarkAttribute(name)) throw new Error(`no mark has the attribute "${name}"`);
    const bare = value === undefined || (typeof value === 'object' && !(value instanceof RegExp));
    const wanted = bare ? undefined : (value as Expected);
    const opts = bare ? (value as MatchOptions | undefined) : options;
    return assert(this, 'toHaveAttribute', locator, [name, wanted], opts, () => {
      const found = locator.single();
      if (!found) return { holds: this.isNot, received: 'no element' };
      const actual = found.element.attribs[name];
      let holds = actual !== undefined;
      if (holds && wanted !== undefined) {
        holds = wanted instanceof RegExp ? wanted.test(actual) : actual === wanted;
      }
      return { holds, received: actual ?? null };
    });
  },
  toHaveCSS(
    this: MatcherState,
    locator: GpuiLocator,
    property: string,
    value: Expected,
    options?: MatchOptions,
  ) {
    checkStyleProperty(property);
    return onMark(this, 'toHaveCSS', locator, [property, value], options, (mark) => {
      const actual = styleOf(mark, property);
      const holds = value instanceof RegExp ? value.test(actual) : actual === value;
      return { holds, received: actual };
    });
  },
  toHaveRole(this: MatcherState, locator: GpuiLocator, role: string, options?: MatchOptions) {
    return onMark(this, 'toHaveRole', locator, role, options, (mark) => ({
      holds: mark.role === role,
      received: mark.role ?? null,
    }));
  },
  toHaveAccessibleName(
    this: MatcherState,
    locator: GpuiLocator,
    name: Expected,
    options?: TextOptions,
  ) {
    return onMark(this, 'toHaveAccessibleName', locator, name, options, (mark) => {
      const actual = mark.label ?? textContent(mark);
      return { holds: textIs(actual, name, false, options?.ignoreCase), received: actual };
    });
  },
  /** The text of what the control names in `aria-describedby`, else of the hover card drawn for
   * it. */
  toHaveAccessibleDescription(
    this: MatcherState,
    locator: GpuiLocator,
    description: Expected,
    options?: TextOptions,
  ) {
    return assert(this, 'toHaveAccessibleDescription', locator, description, options, () => {
      const found = locator.single();
      if (!found) return { holds: this.isNot, received: 'no element' };
      const { doc, element } = found;
      const named = element.attribs['aria-describedby'];
      const testid = element.attribs['data-testid'];
      const selector = named
        ? `[data-testid="${named}"]`
        : `[data-slot="tooltip-content"][data-for="${testid}"]`;
      const actual = selectAll(selector, doc.root)
        .map((node) => textContent(doc.mark(node)))
        .join(' ');
      return {
        holds: textIs(actual, description, false, options?.ignoreCase),
        received: actual,
      };
    });
  },
  toHaveClass: unsupported(
    'toHaveClass',
    'a mark has no classes; assert a data-* value, or tag the test @web',
  ),
  toContainClass: unsupported(
    'toContainClass',
    'a mark has no classes; assert a data-* value, or tag the test @web',
  ),
  toHaveJSProperty: unsupported('toHaveJSProperty', 'there is no DOM object; tag the test @web'),
  toHaveScreenshot: unsupported('toHaveScreenshot', 'pictures are compared by the visual specs'),
  async toPass(this: MatcherState, run: () => unknown, options?: MatchOptions) {
    const result = await retry(
      async () => void (await run()),
      options?.timeout ?? TO_PASS_TIMEOUT,
      this.isNot,
    );
    return { pass: result.pass, message: () => result.message, name: 'toPass' };
  },
};

/** Runs `attempt` until it stops throwing (or, negated, starts to), passing virtual time. */
async function retry(
  attempt: () => Promise<void>,
  timeout: number,
  isNot: boolean,
): Promise<{ pass: boolean; message: string; error: unknown }> {
  if (!session) throw new Error('no GPUI session: expect was used outside a test');
  const result = await session.until(async () => {
    try {
      await attempt();
      return { ok: !isNot, pass: true, error: undefined as unknown };
    } catch (error) {
      return { ok: isNot, pass: false, error: error as unknown };
    }
  }, timeout);
  const message = result.error instanceof Error ? result.error.message : String(result.error ?? '');
  return { pass: result.pass, message, error: result.error };
}

interface PollOptions {
  message?: string;
  timeout?: number;
}

/** `expect.poll` on the virtual clock: Playwright's own waits in real time. As Playwright's, a
 * callback that throws rejects at once; only the matcher is retried. */
function pollWith(configured: number | undefined) {
  return (actual: () => unknown, options: PollOptions | string = {}): unknown => {
    const { message, timeout = configured ?? POLL_TIMEOUT } =
      typeof options === 'string' ? { message: options } : options;
    const build = (isNot: boolean): unknown =>
      new Proxy(
        {},
        {
          get(_target, name) {
            if (name === 'not') return build(!isNot);
            if (typeof name !== 'string' || name === 'then') return undefined;
            return (...args: unknown[]) =>
              pollUntil(timeout, actual, name, async (value) => {
                const assertion = playwrightExpect(value, message);
                const matchersOf = (isNot ? assertion.not : assertion) as unknown as Record<
                  string,
                  (...all: unknown[]) => unknown
                >;
                await matchersOf[name](...args);
              });
          },
        },
      );
    return build(false);
  };
}

async function pollUntil(
  timeout: number,
  actual: () => unknown,
  matcher: string,
  match: (value: unknown) => Promise<void>,
): Promise<void> {
  if (!session) throw new Error('no GPUI session: expect was used outside a test');
  const result = await session.until(async () => {
    let value: unknown;
    try {
      value = await actual();
    } catch (error) {
      // Like Playwright's poll: a throwing read is a failed check, retried until the timeout.
      const cause = error instanceof Error ? error.message : String(error);
      return {
        ok: false,
        error: new Error(`expect(received).${matcher}(): the polled function threw\n${cause}`),
      };
    }
    try {
      await match(value);
      return { ok: true, error: undefined as unknown };
    } catch (error) {
      return { ok: false, error: error as unknown };
    }
  }, timeout);
  if (!result.ok) throw result.error;
}

function withPoll(instance: typeof playwrightExpect, timeout?: number): typeof playwrightExpect {
  return new Proxy(instance, {
    get(target, name, receiver) {
      if (name === 'poll') return pollWith(timeout);
      if (name === 'configure') {
        return (config: Parameters<typeof playwrightExpect.configure>[0]) =>
          withPoll(target.configure(config) as typeof playwrightExpect, config.timeout ?? timeout);
      }
      return Reflect.get(target, name, receiver);
    },
  });
}

export const gpuiExpect = withPoll(
  playwrightExpect.extend(matchers as never) as unknown as typeof playwrightExpect,
) as unknown as UiExpect;
