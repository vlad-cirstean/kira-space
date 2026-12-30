import { expect, style, controlsTest as test } from './fixtures';

// One control of every face kind, on the controls page: what hover, focus, a press, a chosen and a
// disabled one look like.

const HOVER = 'rgb(39, 39, 44)';
const SELECT = 'rgb(54, 54, 60)';
const ELEVATED = 'rgb(33, 33, 37)';
const FOCUS = 'rgb(161, 161, 170)';

const KINDS = ['control', 'row', 'cell', 'tab', 'link', 'text'] as const;
const FILLED = ['control', 'row', 'cell', 'tab'];
const CURSOR: Record<string, string> = { link: 'pointer', text: 'text' };

const cell = (kind: string, state: string) => `[data-testid="gallery-state-${kind}-${state}"]`;

// The section sits below the first screen of the page.
test.beforeEach(async ({ kira }) => {
  await kira.window.setViewportSize({ width: 1400, height: 2400 });
});
const last = '[data-testid="gallery-state-last"]';

test('only a filled kind takes a fill under the pointer, and each kind its cursor', async ({
  kira,
}) => {
  const page = kira.window;
  for (const kind of KINDS) {
    const rest = page.locator(cell(kind, 'rest'));
    await rest.hover();
    const fill = expect.poll(() => style(rest, 'background-color'));
    if (FILLED.includes(kind)) await fill.toBe(HOVER);
    else await fill.not.toBe(HOVER);
    expect(await style(rest, 'cursor')).toBe(CURSOR[kind] ?? 'default');
  }
});

test('a chosen one is filled, a tab as the active tab is', async ({ kira }) => {
  const page = kira.window;
  for (const kind of KINDS) {
    const chosen = page.locator(cell(kind, 'selected'));
    await chosen.hover();
    await expect(chosen).toHaveCSS('background-color', kind === 'tab' ? ELEVATED : SELECT);
  }
});

test('a disabled one is faded and answers nothing', async ({ kira }) => {
  const page = kira.window;
  for (const kind of KINDS) {
    const off = page.locator(cell(kind, 'disabled'));
    await expect(off).toHaveCSS('opacity', '0.5');
    await off.hover();
    expect(await style(off, 'background-color')).not.toBe(HOVER);
    await off.click({ force: true });
  }
  await expect(page.locator(last)).toHaveText('none');
});

test('keys ring the focused one and press it, a pointer press rings nothing', async ({ kira }) => {
  const page = kira.window;
  for (const kind of KINDS) {
    const rest = page.locator(cell(kind, 'rest'));
    const chosen = page.locator(cell(kind, 'selected'));

    await chosen.click();
    await expect(page.locator(last)).toHaveText(`${kind}-selected`);
    await expect(chosen).not.toHaveCSS('border-color', FOCUS);

    // Back and forward once, so the focus arrives by key.
    await rest.focus();
    await page.keyboard.press('Tab');
    await page.keyboard.press('Shift+Tab');
    await expect(rest).toBeFocused();
    await expect(rest).toHaveCSS('border-color', FOCUS);

    await page.keyboard.press('Enter');
    await expect(page.locator(last)).toHaveText(`${kind}-rest`);
    await chosen.click();
    await rest.focus();
    await page.keyboard.press('Space');
    await expect(page.locator(last)).toHaveText(`${kind}-rest`);
  }
});
