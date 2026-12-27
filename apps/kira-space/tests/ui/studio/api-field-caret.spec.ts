import { expect, scroll, apiTest as test, type UiLocator, type UiPage } from '../fixtures';
import { openHttpModeAndNewRequest } from './support/apiMode';

async function headerValue(page: UiPage, value: string): Promise<UiLocator> {
  await page.click('[data-testid="http-request-pane-headers"]');
  const row = page.locator('[data-testid="http-header-row"]').first();
  await row.locator('[data-testid="http-header-name"]').fill('X-A');
  const field = row.locator('[data-testid="http-header-value"]');
  await field.fill(value);
  return field;
}

test('multi-line cell keeps native Up/Down; one-line cell still steps rows', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: [] });
  await openHttpModeAndNewRequest(page);
  const field = await headerValue(page, 'a\nb');
  await field.click();
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('End');
  await page.keyboard.press('ArrowUp');
  await expect(field).toBeFocused();
  await page.keyboard.type('X');
  await expect(field).toHaveValue(/^a?Xa?\nb$/);

  await field.fill('one line');
  await field.focus();
  await page.keyboard.press('ArrowDown');
  const second = page.locator('[data-testid="http-header-row"]').nth(1);
  await expect(second.locator('[data-testid="http-header-value"]')).toBeFocused();
});

test('a lone CR in a param value grows the box to two lines', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: [] });
  await openHttpModeAndNewRequest(page);
  await page.fill('[data-testid="http-url"]', 'https://x.io/a?k=one%20{{x}}%0Dtwo%20words');
  const value = page.locator('[data-testid="http-param-value"]').first();
  await expect(value).toBeVisible();
  const fits = await scroll(value)
    .read()
    .then((s) => s.height <= s.clientHeight);
  expect(fits).toBe(true);
  expect(
    await scroll(value)
      .read()
      .then((s) => s.clientHeight),
  ).toBeGreaterThan(30);
});
