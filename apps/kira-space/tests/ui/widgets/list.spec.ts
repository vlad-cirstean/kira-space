import { expect, listsTest as test } from './fixtures';

// The virtual list of the lists page: windowed rows, one selected row, the keys that move it.

const row = (n: number) => `[data-testid="plain-row-${n}"]`;

test('only the rows near the top are drawn', async ({ kira }) => {
  const page = kira.window;
  await expect(page.locator(row(0))).toBeVisible();
  await expect(page.locator(row(150))).toHaveCount(0);
});

test('a click selects one row', async ({ kira }) => {
  const page = kira.window;
  await page.locator(row(3)).click();
  await expect(page.locator(row(3))).toHaveAttribute('data-selected', 'true');
  await page.locator(row(4)).click();
  await expect(page.locator(row(4))).toHaveAttribute('data-selected', 'true');
  await expect(page.locator(row(3))).toHaveAttribute('data-selected', 'false');
});

test('Down and Up move the selection by one row', async ({ kira }) => {
  const page = kira.window;
  await page.locator(row(6)).click();
  await page.keyboard.press('ArrowDown');
  await expect(page.locator(row(7))).toHaveAttribute('data-selected', 'true');
  await page.keyboard.press('ArrowUp');
  await page.keyboard.press('ArrowUp');
  await expect(page.locator(row(5))).toHaveAttribute('data-selected', 'true');
  await expect(page.locator(row(7))).toHaveAttribute('data-selected', 'false');
});

test('Home and End jump to the first and last row, scrolling it into view', async ({ kira }) => {
  const page = kira.window;
  await page.locator(row(3)).click();
  await page.keyboard.press('End');
  await expect(page.locator(row(199))).toBeVisible();
  await expect(page.locator(row(199))).toHaveAttribute('data-selected', 'true');
  await page.keyboard.press('Home');
  await expect(page.locator(row(0))).toHaveAttribute('data-selected', 'true');
  await expect(page.locator(row(199))).toHaveCount(0);
});

test('Up on the first row stays on it', async ({ kira }) => {
  const page = kira.window;
  await page.locator(row(0)).click();
  await page.keyboard.press('ArrowUp');
  await expect(page.locator(row(0))).toHaveAttribute('data-selected', 'true');
});

test('the compact list has six rows', async ({ kira }) => {
  const page = kira.window;
  await expect(
    page.getByTestId('gallery-list-compact').locator('[data-testid^="compact-row-"]'),
  ).toHaveCount(6);
});
