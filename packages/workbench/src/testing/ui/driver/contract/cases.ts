/** The driver contract: one list of cases, run by both drivers against the same probe screen
 * (`probe/` on web, the `probe` view on GPUI). Where the two differ on purpose, the case says so.
 * An app's spec calls `defineDriverContract` with its probe fixtures. */
import type { TestType } from '@playwright/test';
import type { UiPage } from '@workbench/testing/ui/driver/api';
import { emitWailsEvent } from '../../mockRuntime.ts';
import type { ControlLogEntry, ControlSnapshot } from '../calls.ts';
import { expect } from '../expect.ts';
import { clipboard, report, scroll, settle, style } from '../web.ts';

export interface ProbeApp {
  readonly window: UiPage;
  readonly control: {
    log(): readonly ControlLogEntry[];
    release(channel: string): void;
  };
}

export type ProbeRelaunch = (options?: { control?: ControlSnapshot[] }) => Promise<ProbeApp>;

const version = (n: string) => ({ version: n });
const FAST = { timeout: 1_000 };

const open = async (relaunch: ProbeRelaunch): Promise<UiPage> => (await relaunch()).window;

/** `channel` is the one the app's matcher gives `AppService.Info`, the probe's only call. */
export function defineDriverContract<T extends { relaunch: ProbeRelaunch }>(
  test: TestType<T, object>,
  channel: string,
): void {
  const controlFor = (snapshots: Array<Omit<ControlSnapshot, 'channel'>>): ControlSnapshot[] =>
    snapshots.map((snapshot) => ({ channel, ...snapshot }));

  test('text: count, order, nth and all', async ({ relaunch }: { relaunch: ProbeRelaunch }) => {
    const page = await open(relaunch);
    const words = page.getByTestId('word');
    await expect(words).toHaveCount(3);
    await expect(words).toHaveText(['alpha', 'beta', 'gamma']);
    await expect(words.nth(1)).toHaveText('beta');
    await expect(words.first()).toContainText('alp');
    await expect(words.last()).toHaveText(/^gam/);
    expect(await words.allInnerTexts()).toEqual(['alpha', 'beta', 'gamma']);
    expect((await words.all()).length).toBe(3);
  });

  test('text: white space is collapsed and a wrapped line stays one text', async ({
    relaunch,
  }: {
    relaunch: ProbeRelaunch;
  }) => {
    const page = await open(relaunch);
    await expect(page.getByTestId('spaced')).toHaveText('two spaces');
    await expect(page.getByTestId('wrapped')).toHaveText('one two three four five six');
  });

  test('find: filter, :has, :has-text and >>', async ({
    relaunch,
  }: {
    relaunch: ProbeRelaunch;
  }) => {
    const page = await open(relaunch);
    const items = page.getByTestId('item');
    await expect(items.filter({ hasText: 'an' })).toHaveAttribute('data-id', 'b');
    await expect(items.filter({ hasNotText: 'an' })).toHaveCount(2);
    await expect(items.filter({ has: page.getByTestId('item-tag') })).toHaveAttribute(
      'data-id',
      'b',
    );
    await expect(items.filter({ hasNot: page.getByTestId('item-tag') })).toHaveCount(2);
    await expect(page.locator('[data-testid="item"]:has([data-testid="item-tag"])')).toHaveCount(1);
    await expect(page.locator('[data-testid="item"]:has-text("cherry")')).toHaveCount(1);
    await expect(page.locator('[data-testid="list"] >> [data-testid="item-name"]')).toHaveCount(3);
    await expect(page.locator('[data-testid="item"][data-id="a"]')).toHaveText('Apple');
  });

  test('find: and, or, role, text and test id', async ({
    relaunch,
  }: {
    relaunch: ProbeRelaunch;
  }) => {
    const page = await open(relaunch);
    await expect(page.getByTestId('plain').or(page.getByTestId('arm'))).toHaveCount(2);
    await expect(
      page.getByRole('button', { name: 'Plain' }).and(page.getByTestId('plain')),
    ).toHaveCount(1);
    await expect(page.getByText('Banana')).toHaveCount(1);
    await expect(page.getByLabel('First')).toHaveCount(1);
  });

  test('click: counts, and a double click is two', async ({
    relaunch,
  }: {
    relaunch: ProbeRelaunch;
  }) => {
    const page = await open(relaunch);
    await page.getByTestId('plain').click();
    await expect(page.getByTestId('plain-count')).toHaveText('1');
    await page.getByTestId('plain').dblclick();
    await expect(page.getByTestId('plain-count')).toHaveText('3');
  });

  test('click: a covered button fails with what covers it', async ({
    relaunch,
  }: {
    relaunch: ProbeRelaunch;
  }) => {
    const page = await open(relaunch);
    await expect(page.getByTestId('covered').click(FAST)).rejects.toThrow(
      /intercepts pointer events/,
    );
  });

  test('click: a disabled button fails', async ({ relaunch }: { relaunch: ProbeRelaunch }) => {
    const page = await open(relaunch);
    const button = page.getByTestId('disabled');
    await expect(button).toBeDisabled();
    await expect(button).not.toBeEnabled();
    expect(await button.isEnabled()).toBe(false);
    await expect(button.click(FAST)).rejects.toThrow(/not enabled/);
  });

  test('click: waits for a button a timer enables', async ({
    relaunch,
  }: {
    relaunch: ProbeRelaunch;
  }) => {
    const page = await open(relaunch);
    await page.getByTestId('arm').click();
    await page.getByTestId('later').click();
    await expect(page.getByTestId('later-result')).toHaveText('clicked');
  });

  test('click: waits for a popup over the target to close', async ({
    relaunch,
  }: {
    relaunch: ProbeRelaunch;
  }) => {
    const page = await open(relaunch);
    await page.getByTestId('open-popup').click();
    await expect(page.getByTestId('popup')).toBeVisible();
    await page.getByTestId('under').click();
    await expect(page.getByTestId('under-count')).toHaveText('1');
    await expect(page.getByTestId('popup')).toHaveCount(0);
  });

  test('click: scrolls a row into view', async ({ relaunch }: { relaunch: ProbeRelaunch }) => {
    const page = await open(relaunch);
    await page.locator('[data-testid="row"][data-row="40"]').click();
    await expect(page.getByTestId('picked')).toHaveText('row 40');
  });

  test('visible: zero size, clipped and removed are not', async ({
    relaunch,
  }: {
    relaunch: ProbeRelaunch;
  }) => {
    const page = await open(relaunch);
    await expect(page.getByTestId('zero')).toBeHidden();
    await expect(page.getByTestId('zero')).not.toBeVisible();
    await expect(page.getByTestId('removable')).toBeVisible();
    await page.getByTestId('remove').click();
    await expect(page.getByTestId('removable')).toBeHidden();
    await expect(page.getByTestId('removable')).not.toBeAttached();
  });

  test('visible: a scrolled-out element differs per driver', async ({
    relaunch,
  }: {
    relaunch: ProbeRelaunch;
  }) => {
    const page = await open(relaunch);
    const { driver } = await report(page);
    const row = page.locator('[data-testid="row"][data-row="40"]');
    const clipped = page.getByTestId('clipped');
    await expect(row).toBeAttached();
    await expect(clipped).toBeAttached();
    // Playwright counts what an ancestor scrolled or clipped away. GPUI sees the content mask and
    // calls it neither, so no claim on it holds in either direction.
    for (const target of [row, clipped]) {
      if (driver === 'web') {
        await expect(target).toBeVisible();
        continue;
      }
      await expect(async () => {
        await expect(target).toBeVisible(FAST);
      }).rejects.toThrow(/clipped/);
      await expect(async () => {
        await expect(target).not.toBeVisible(FAST);
      }).rejects.toThrow(/clipped/);
      await expect(async () => {
        await expect(target).toBeHidden(FAST);
      }).rejects.toThrow(/clipped/);
      await expect(target.waitFor({ state: 'hidden', ...FAST })).rejects.toThrow(/clipped/);
      await expect(target.isVisible()).rejects.toThrow(/clipped/);
    }
  });

  test('input: fill, value and clear', async ({ relaunch }: { relaunch: ProbeRelaunch }) => {
    const page = await open(relaunch);
    const input = page.getByTestId('first-input');
    await input.fill('hello world');
    await expect(input).toHaveValue('hello world');
    expect(await input.inputValue()).toBe('hello world');
    await input.fill('again');
    await expect(input).toHaveValue('again');
    await input.clear();
    await expect(input).toHaveValue('');
    await expect(input).toBeEmpty();
  });

  test('input: typed keys go to the focused input', async ({
    relaunch,
  }: {
    relaunch: ProbeRelaunch;
  }) => {
    const page = await open(relaunch);
    const input = page.getByTestId('first-input');
    await input.click();
    await page.keyboard.type('abc');
    await input.pressSequentially('def');
    await expect(input).toHaveValue('abcdef');
    await page.keyboard.press('Backspace');
    await expect(input).toHaveValue('abcde');
  });

  test('keys: Tab moves focus, Enter submits and Escape is seen', async ({
    relaunch,
  }: {
    relaunch: ProbeRelaunch;
  }) => {
    const page = await open(relaunch);
    const first = page.getByTestId('first-input');
    await first.fill('sent');
    await expect(first).toBeFocused();
    await first.press('Enter');
    await expect(page.getByTestId('submitted')).toHaveText('sent');
    await first.press('Escape');
    await expect(page.getByTestId('escaped')).toHaveText('yes');
    await page.keyboard.press('Tab');
    await expect(page.getByTestId('second-input')).toBeFocused();
    await expect(first).not.toBeFocused();
  });

  test('checkbox: check and uncheck', async ({ relaunch }: { relaunch: ProbeRelaunch }) => {
    const page = await open(relaunch);
    const box = page.getByTestId('checkbox');
    await expect(box).not.toBeChecked();
    await box.check();
    await expect(box).toBeChecked();
    expect(await box.isChecked()).toBe(true);
    await box.uncheck();
    await expect(box).not.toBeChecked();
  });

  test('clipboard: what the app copied is read back', async ({
    relaunch,
  }: {
    relaunch: ProbeRelaunch;
  }) => {
    const page = await open(relaunch);
    await page.getByTestId('copy').click();
    await expect.poll(() => clipboard.read(page)).toBe('copied');
  });

  test('attributes: data values and the ones the element gives', async ({
    relaunch,
  }: {
    relaunch: ProbeRelaunch;
  }) => {
    const page = await open(relaunch);
    const toggle = page.getByTestId('toggle');
    const tab = page.getByTestId('tab');
    await expect(toggle).toHaveAttribute('aria-expanded', 'false');
    await toggle.click();
    await expect(toggle).toHaveAttribute('aria-expanded', 'true');
    await expect(tab).toHaveAttribute('aria-selected', 'true');
    expect(await page.getByTestId('word').first().getAttribute('data-index')).toBe('0');
    expect(await toggle.getAttribute('data-missing')).toBeNull();
    await expect(toggle).not.toHaveAttribute('data-missing', /.*/);
  });

  test('style and classes: colours are read, classes only on web', async ({
    relaunch,
  }: {
    relaunch: ProbeRelaunch;
  }) => {
    const page = await open(relaunch);
    const lying = page.getByTestId('lying');
    await expect(lying).toHaveCSS('background-color', 'rgb(221, 221, 221)');
    expect(await style(lying, 'color')).toBe('rgb(204, 0, 0)');
    const { driver } = await report(page);
    if (driver === 'web') await expect(page.getByTestId('tab')).toHaveClass(/tab-off/);
    else {
      await expect(async () => {
        await expect(page.getByTestId('tab')).not.toHaveClass(/tab-off/);
      }).rejects.toThrow(/no meaning on GPUI/);
    }
  });

  test('lying mark: the text is what the element draws, not what a value claims', async ({
    relaunch,
  }) => {
    const page = await open(relaunch);
    const lying = page.getByTestId('lying');
    await expect(lying).toHaveText('Red');
    await expect(lying).toHaveAttribute('data-label', 'Green');
    await expect(async () => {
      await expect(lying).toHaveText('Green', FAST);
    }).rejects.toThrow(/toHaveText/);
  });

  test('scroll: read and move', async ({ relaunch }: { relaunch: ProbeRelaunch }) => {
    const page = await open(relaunch);
    const scroller = scroll(page.getByTestId('scroller'));
    await expect
      .poll(() => scroller.read())
      .toMatchObject({ top: 0, height: 1000, clientHeight: 100 });
    await scroller.to({ top: 400 });
    await expect.poll(async () => (await scroller.read()).top).toBe(400);
  });

  test('time: a debounce fires, and not before its time', async ({
    relaunch,
  }: {
    relaunch: ProbeRelaunch;
  }) => {
    const page = await open(relaunch);
    const debounced = page.getByTestId('debounced');
    await expect(debounced).toHaveText('');
    await page.getByTestId('debounce').fill('typed');
    await expect(debounced).toHaveText('');
    await expect(debounced).toHaveText('typed');
  });

  test('time: nothing happens in a settled stretch', async ({
    relaunch,
  }: {
    relaunch: ProbeRelaunch;
  }) => {
    const page = await open(relaunch);
    await page.getByTestId('arm').click();
    await settle(page, 'the timer is a full second away', 100);
    await expect(page.getByTestId('later')).toBeDisabled();
  });

  test('time: a timer that never ends does not stall an assertion', async ({
    relaunch,
  }: {
    relaunch: ProbeRelaunch;
  }) => {
    const page = await open(relaunch);
    const state = page.getByTestId('never-state');
    await page.getByTestId('never').click();
    await expect(state).toContainText(/armed|tick/);
    await expect(async () => {
      await expect(state).toHaveText('done', FAST);
    }).rejects.toThrow(/toHaveText/);
    await expect(state).toContainText('tick');
  });

  test('calls: an answer and an error reach the screen', async ({
    relaunch,
  }: {
    relaunch: ProbeRelaunch;
  }) => {
    const { window: page, control } = await relaunch({
      control: controlFor([
        { args: {}, response: version('1.2.3') },
        { args: { bad: true }, error: { code: 'E_PROBE', message: 'refused' } },
      ]),
    });
    await page.getByTestId('call').click();
    await expect(page.getByTestId('call-result')).toHaveText('1.2.3');
    await expect.poll(() => control.log().map((entry) => entry.channel)).toEqual([channel]);
  });

  test('calls: an error answer', async ({ relaunch }: { relaunch: ProbeRelaunch }) => {
    const { window: page } = await relaunch({
      control: controlFor([{ error: { code: 'E_PROBE', message: 'refused' } }]),
    });
    await page.getByTestId('call').click();
    await expect(page.getByTestId('call-result')).toContainText('refused');
  });

  test('calls: a held answer waits for release', async ({
    relaunch,
  }: {
    relaunch: ProbeRelaunch;
  }) => {
    const { window: page, control } = await relaunch({
      control: controlFor([{ hold: true, response: version('held') }]),
    });
    await page.getByTestId('call-held').click();
    await settle(page, 'a held call stays unanswered', 200);
    await expect(page.getByTestId('held-result')).toHaveText('none');
    control.release(channel);
    await expect(page.getByTestId('held-result')).toHaveText('held');
  });

  test('calls: an answer after its view closed changes nothing', async ({
    relaunch,
  }: {
    relaunch: ProbeRelaunch;
  }) => {
    const { window: page, control } = await relaunch({
      control: controlFor([{ hold: true, response: version('too-late') }]),
    });
    await expect(page.getByTestId('panel')).toBeVisible();
    await page.getByTestId('call-held').click();
    await page.getByTestId('close-panel').click();
    await expect(page.getByTestId('panel')).toHaveCount(0);
    control.release(channel);
    await settle(page, 'the late answer has no view to reach', 100);
    await expect(page.getByText('too-late')).toHaveCount(0);
  });

  test('calls: two answers can arrive out of order', async ({
    relaunch,
  }: {
    relaunch: ProbeRelaunch;
  }) => {
    const { window: page, control } = await relaunch({
      control: controlFor([
        { args: { n: 1 }, hold: true, response: version('one') },
        { args: { n: 2 }, response: version('two') },
      ]),
    });
    await page.getByTestId('call-two').click();
    await expect(page.getByTestId('answer')).toHaveText(['two']);
    control.release(channel);
    await expect(page.getByTestId('answer')).toHaveText(['two', 'one']);
  });

  test('events: a pushed event reaches the app', async ({
    relaunch,
  }: {
    relaunch: ProbeRelaunch;
  }) => {
    const page = await open(relaunch);
    await emitWailsEvent(page, 'probe:event', { text: 'pushed' });
    await expect(page.getByTestId('event')).toHaveText('pushed');
  });

  test('must fail: a call nothing mocks is recorded', async ({
    relaunch,
  }: {
    relaunch: ProbeRelaunch;
  }) => {
    const page = await open(relaunch);
    await page.getByTestId('call').click();
    await expect(page.getByTestId('call-result')).toContainText('no fixture snapshot');
    expect((await report(page)).misses).toEqual([channel]);
  });

  test('must fail: a logged error is recorded', async ({
    relaunch,
  }: {
    relaunch: ProbeRelaunch;
  }) => {
    const page = await open(relaunch);
    await page.getByTestId('log-error').click();
    const errors: string[] = [];
    await expect
      .poll(async () => {
        errors.push(...(await report(page)).errors);
        return errors.join('\n');
      })
      .toContain('probe logged error');
  });

  test('must fail: a crash is recorded', async ({ relaunch }: { relaunch: ProbeRelaunch }) => {
    const page = await open(relaunch);
    await page.getByTestId('panic').click();
    const errors: string[] = [];
    await expect
      .poll(async () => {
        errors.push(...(await report(page)).errors);
        return errors.join('\n');
      })
      .toContain('probe panic');
  });

  test('must fail: text no mark records is reported on GPUI', async ({
    relaunch,
  }: {
    relaunch: ProbeRelaunch;
  }) => {
    const page = await open(relaunch);
    await page.getByTestId('raw').click();
    const { driver, rawText } = await report(page);
    expect(rawText).toEqual(driver === 'gpui' ? ['unmarked words'] : []);
  });

  test('must fail: an assertion on an absent element, negated too', async ({
    relaunch,
  }: {
    relaunch: ProbeRelaunch;
  }) => {
    const page = await open(relaunch);
    const absent = page.getByTestId('absent');
    await expect(async () => {
      await expect(absent).toBeVisible(FAST);
    }).rejects.toThrow(/toBeVisible/);
    await expect(async () => {
      await expect(absent).not.toContainText('x', FAST);
    }).rejects.toThrow(/toContainText/);
    await expect(async () => {
      await expect(absent).not.toHaveAttribute('data-x', 'y', FAST);
    }).rejects.toThrow(/toHaveAttribute/);
    await expect(absent.click(FAST)).rejects.toThrow();
  });

  test('must fail: two matches break strict mode', async ({
    relaunch,
  }: {
    relaunch: ProbeRelaunch;
  }) => {
    const page = await open(relaunch);
    const twins = page.getByTestId('twin');
    await expect(twins.click(FAST)).rejects.toThrow(/strict mode violation/);
    await expect(async () => {
      await expect(twins).toHaveText('one', FAST);
    }).rejects.toThrow(/strict mode violation/);
  });

  // Each drains nothing, so what went wrong is left for the fixture teardown. On GPUI that fails
  // the test, which `test.fail` then expects: a teardown that let it pass turns the case red.
  // Marked after the act, so a failing act stays a failure. Web has no such teardown.
  const UNDRAINED: ReadonlyArray<readonly [string, string, string | RegExp]> = [
    ['a call nothing mocks', 'call', 'call-result'],
    ['a logged error', 'log-error', 'plain-count'],
    ['a crash', 'panic', 'plain-count'],
    ['text no mark records', 'raw', 'plain-count'],
    ['a timer left running', 'leak', 'plain-count'],
  ];
  for (const [what, button, seen] of UNDRAINED) {
    test(`teardown: ${what} fails the test`, async ({ relaunch }: { relaunch: ProbeRelaunch }) => {
      const page = await open(relaunch);
      const { driver } = await report(page);
      await page.getByTestId(button).click();
      // Lets the app act before the view closes.
      await expect(page.getByTestId(seen)).toHaveText(
        button === 'call' ? /no fixture snapshot/ : '0',
      );
      test.fail(driver === 'gpui', 'the fixture teardown is the claim');
    });
  }

  test('page: reload starts over', async ({ relaunch }: { relaunch: ProbeRelaunch }) => {
    const page = await open(relaunch);
    await page.getByTestId('plain').click();
    await expect(page.getByTestId('plain-count')).toHaveText('1');
    await page.reload();
    await expect(page.getByTestId('plain-count')).toHaveText('0');
  });
}
