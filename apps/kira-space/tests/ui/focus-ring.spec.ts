import { expect, test } from './fixtures';

async function resolveFocusColor(window: import('@playwright/test').Page): Promise<string> {
  return window.evaluate(() => {
    const span = document.createElement('span');
    span.style.color = 'var(--kira-focus)';
    document.body.appendChild(span);
    const color = getComputedStyle(span).color;
    span.remove();
    return color;
  });
}

// Capped and asserted so a future tab-order change fails loudly instead of silently sampling the
// wrong element.
async function tabUntilTestId(
  window: import('@playwright/test').Page,
  testid: string,
): Promise<void> {
  const cap = 30;
  for (let i = 0; i < cap; i++) {
    await window.keyboard.press('Tab');
    const current = await window.evaluate(() =>
      document.activeElement?.getAttribute('data-testid'),
    );
    if (current === testid) return;
  }
  throw new Error(`tabUntilTestId: never reached [data-testid="${testid}"] within ${cap} tabs`);
}

test('settings dialog Input and Button focus rings never animate', async ({ kira }) => {
  const { window } = kira;
  await window.click('[data-testid="open-settings"]');
  await expect(window.locator('[data-testid="settings-dialog"]')).toBeVisible();
  await window.click('[data-testid="settings-section-Git"]');

  const focusColor = await resolveFocusColor(window);

  // Input: the dialog auto-focuses its first field, so it's blurred first — a no-op focus() would
  // start no transition and false-pass the pre-fix run.
  const input = window.locator('[data-testid="settings-git-path"]');
  await window.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await expect.poll(() => input.evaluate((el) => el.getAnimations().length)).toBe(0);
  const inputSample = await input.evaluate((el) => {
    (el as HTMLElement).focus();
    const outlineTransitions: string[] = [];
    for (const animation of el.getAnimations()) {
      const prop = (animation as CSSTransition).transitionProperty;
      if (typeof prop === 'string' && prop.startsWith('outline')) outlineTransitions.push(prop);
    }
    return {
      focusVisible: el.matches(':focus-visible'),
      outlineColor: getComputedStyle(el).outlineColor,
      outlineTransitions,
    };
  });
  expect(inputSample.focusVisible).toBe(true);
  expect(inputSample.outlineColor).toBe(focusColor);
  expect(inputSample.outlineTransitions).toEqual([]);

  // Button.
  await tabUntilTestId(window, 'settings-save');
  const buttonSample = await window.evaluate(() => {
    const el = document.activeElement as HTMLElement;
    const outlineTransitions: string[] = [];
    for (const animation of el.getAnimations()) {
      const prop = (animation as CSSTransition).transitionProperty;
      if (typeof prop === 'string' && prop.startsWith('outline')) outlineTransitions.push(prop);
    }
    return {
      focusVisible: el.matches(':focus-visible'),
      outlineColor: getComputedStyle(el).outlineColor,
      outlineTransitions,
    };
  });
  expect(buttonSample.focusVisible).toBe(true);
  expect(buttonSample.outlineColor).toBe(focusColor);
  expect(buttonSample.outlineTransitions).toEqual([]);
});
