import { expect, listsTest as test } from './fixtures';

// The searchable, capped option list of the lists page: states, ranking, cap, keys.

const option = (id: string, value: string) => `[data-testid="${id}-option-${value}"]`;
const options = (id: string) => `[data-testid^="${id}-option-"]`;
const search = (id: string) => `[data-testid="${id}-search"]`;

test('a long list shows the first five options and a show-more row', async ({ kira }) => {
  const page = kira.window;
  await expect(page.locator(options('gallery-combobox'))).toHaveCount(5);
  await expect(page.locator(option('gallery-combobox', 'o0'))).toHaveText('Option 0');
  await expect(page.getByTestId('gallery-combobox-more')).toBeVisible();
});

test('show more reveals five options at a time', async ({ kira }) => {
  const page = kira.window;
  await page.getByTestId('gallery-combobox-more').click();
  await expect(page.locator(options('gallery-combobox'))).toHaveCount(10);
});

test('typing ranks the options and drops those that do not match', async ({ kira }) => {
  const page = kira.window;
  await page.locator(search('gallery-combobox')).fill('Option 33');
  await expect(page.locator(option('gallery-combobox', 'o33'))).toBeVisible();
  await expect(page.locator(option('gallery-combobox', 'o0'))).toHaveCount(0);
  await expect(page.getByTestId('gallery-combobox-more')).toHaveCount(0);
});

test('Down highlights the first option, then the next; Up goes back', async ({ kira }) => {
  const page = kira.window;
  const lit = (value: string) => page.locator(option('gallery-combobox', value));
  await page.locator(search('gallery-combobox')).click();
  await page.keyboard.press('ArrowDown');
  await expect(lit('o0')).toHaveAttribute('data-highlighted', '');
  await page.keyboard.press('ArrowDown');
  await expect(lit('o1')).toHaveAttribute('data-highlighted', '');
  await expect(lit('o0')).not.toHaveAttribute('data-highlighted', '');
  await page.keyboard.press('ArrowUp');
  await expect(lit('o0')).toHaveAttribute('data-highlighted', '');
});

test('Escape clears the typed text', async ({ kira }) => {
  const page = kira.window;
  const input = page.locator(search('gallery-combobox'));
  await input.fill('Option 3');
  await page.keyboard.press('Escape');
  await expect(input).toHaveValue('');
  await expect(page.locator(options('gallery-combobox'))).toHaveCount(5);
});

test('an empty list says so', async ({ kira }) => {
  const page = kira.window;
  await expect(page.getByTestId('gallery-combobox-empty-empty')).toHaveText('No options');
});

test('a list that is still loading shows no options', async ({ kira }) => {
  const page = kira.window;
  await expect(page.locator(options('gallery-combobox-loading'))).toHaveCount(0);
  await expect(page.getByText(/^Loading/)).toBeVisible();
});

test('a failed list shows the error', async ({ kira }) => {
  const page = kira.window;
  await expect(page.getByTestId('gallery-combobox-error-failed')).toHaveText('Couldn’t load');
});

test('a typed entry offers a custom row, refused when too long', async ({ kira }) => {
  const page = kira.window;
  const input = page.locator(search('gallery-combobox-custom'));
  await expect(page.getByTestId('gallery-combobox-custom-custom')).toHaveCount(0);
  await input.fill('gamma');
  await expect(page.getByTestId('gallery-combobox-custom-custom')).toContainText('Use');
  await input.fill('a name that is far too long');
  await expect(page.getByTestId('gallery-combobox-custom-error')).toHaveText('Too long');
});

test('a disabled option is marked and the current one says so', async ({ kira }) => {
  const page = kira.window;
  await expect(page.locator(option('gallery-combobox-custom', 'b'))).toBeDisabled();
  await expect(page.locator(option('gallery-combobox-custom', 'a'))).toContainText('Current');
});

test('the project picker lists each project with its path', async ({ kira }) => {
  const page = kira.window;
  await expect(page.locator(options('gallery-project-picker'))).toHaveCount(2);
  await expect(page.locator(option('gallery-project-picker', 'p1'))).toContainText('kira-space');
  await expect(page.locator(option('gallery-project-picker', 'p1'))).toContainText(
    '~/Work/kira-space',
  );
});

test('the branch picker groups local and remote branches', async ({ kira }) => {
  const page = kira.window;
  await expect(page.locator(options('gallery-branch-picker'))).toHaveCount(3);
  await expect(page.locator(option('gallery-branch-picker', 'main'))).toContainText('Current');
});

test('picking an option closes the popover', async ({ kira }) => {
  const page = kira.window;
  await page.getByTestId('gallery-picker-popover').click();
  await page.locator(option('gallery-picker-popover', 'dev')).click();
  await expect(page.locator(search('gallery-picker-popover'))).toHaveCount(0);
});

test('Escape in the popover clears the typed text first, then closes it', async ({ kira }) => {
  const page = kira.window;
  await page.getByTestId('gallery-picker-popover').click();
  const input = page.locator(search('gallery-picker-popover'));
  await input.fill('de');
  await page.keyboard.press('Escape');
  await expect(input).toHaveValue('');
  await page.keyboard.press('Escape');
  await expect(input).toHaveCount(0);
});
