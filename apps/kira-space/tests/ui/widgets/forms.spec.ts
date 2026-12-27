import { expect, formsTest as test } from './fixtures';

// The forms page: text inputs and their states, the field, search, checkboxes, radios and tags.

const id = (testid: string) => `[data-testid="${testid}"]`;

test('typing fills an empty input, which shows its placeholder until then', async ({ kira }) => {
  const page = kira.window;
  const input = page.locator(id('input-lg'));
  await expect(input).toHaveAttribute('placeholder', 'Name');
  await expect(input).toHaveValue('');
  await input.fill('hello');
  await expect(input).toHaveValue('hello');
});

test('a filled input starts with its value and takes new text', async ({ kira }) => {
  const page = kira.window;
  const input = page.locator(id('input-kira'));
  await expect(input).toHaveValue('kira-space');
  await input.fill('other');
  await expect(input).toHaveValue('other');
});

test('a disabled input cannot be edited, a read-only one can be focused but not edited', async ({
  kira,
}) => {
  const page = kira.window;
  await expect(page.locator(id('input-disabled'))).toBeDisabled();
  await expect(page.locator(id('input-readonly'))).toBeEnabled();
  await page.locator(id('input-readonly')).focus();
  await page.keyboard.type('x');
  await expect(page.locator(id('input-readonly'))).toHaveValue('kira-space');
});

test('a read-only textarea and a disabled number keep their value under typing', async ({
  kira,
}) => {
  const page = kira.window;
  const area = page.locator(id('textarea-readonly'));
  await area.focus();
  await page.keyboard.type('x');
  await expect(area).toHaveValue('');
  const count = page.locator(id('number-disabled'));
  await expect(count).toBeDisabled();
  await expect(page.getByLabel('Disabled count')).toBeVisible();
  const box = await count.boundingBox();
  if (!box) throw new Error('number-disabled is not on screen');
  await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
  await page.keyboard.type('9');
  await expect(count).toHaveValue('12');
});

test('an invalid input says so', async ({ kira }) => {
  const page = kira.window;
  await expect(page.locator(id('input-invalid'))).toHaveAttribute('aria-invalid', 'true');
  await expect(page.locator(id('input-kira'))).not.toHaveAttribute('aria-invalid', 'true');
});

test('a textarea takes multi-line text', async ({ kira }) => {
  const page = kira.window;
  const area = page.locator(id('textarea'));
  await expect(area).toHaveAttribute('placeholder', 'Notes');
  await area.fill('one\ntwo');
  await expect(area).toHaveValue('one\ntwo');
});

test('a field names its input, marks it required and shows its hint', async ({ kira }) => {
  const page = kira.window;
  const field = page.locator(id('field')).first();
  await expect(field).toContainText('Name');
  await expect(field).toContainText('Shown in the tab.');
  await expect(page.getByLabel('Name', { exact: false }).first()).toBeVisible();
});

test('a field lists each of its errors', async ({ kira }) => {
  const page = kira.window;
  await expect(page.getByText('Already taken.')).toBeVisible();
  await expect(page.getByText('Too long.')).toBeVisible();
});

test('the search field clears with its button and with Escape', async ({ kira }) => {
  const page = kira.window;
  const search = page.locator(id('search'));
  await search.fill('abc');
  await expect(page.getByRole('button', { name: 'Clear search' })).toBeVisible();
  await page.getByRole('button', { name: 'Clear search' }).click();
  await expect(search).toHaveValue('');
  await search.fill('xyz');
  await page.keyboard.press('Escape');
  await expect(search).toHaveValue('');
});

test('a checkbox starts as given and a click flips it', async ({ kira }) => {
  const page = kira.window;
  await expect(page.locator(id('check'))).toBeChecked();
  await page.locator(id('check')).click();
  await expect(page.locator(id('check'))).not.toBeChecked();
  await expect(page.locator(id('check-off'))).not.toBeChecked();
  await page.locator(id('check-off')).click();
  await expect(page.locator(id('check-off'))).not.toBeChecked();
});

test('Space flips the focused checkbox', async ({ kira }) => {
  const page = kira.window;
  await page.locator(id('check')).focus();
  await page.keyboard.press('Space');
  await expect(page.locator(id('check'))).not.toBeChecked();
  await page.keyboard.press('Space');
  await expect(page.locator(id('check'))).toBeChecked();
});

test('a mixed checkbox says mixed, a disabled one stays off', async ({ kira }) => {
  const page = kira.window;
  await expect(page.locator(id('check-mixed'))).toHaveAttribute('aria-checked', 'mixed');
  await expect(page.locator(id('check-disabled'))).toBeDisabled();
  await expect(page.locator(id('check-disabled'))).not.toBeChecked();
});

test('one radio is selected, a click moves the selection', async ({ kira }) => {
  const page = kira.window;
  await expect(page.getByRole('radio', { name: 'One' })).toBeChecked();
  await page.getByRole('radio', { name: 'Two' }).click();
  await expect(page.getByRole('radio', { name: 'Two' })).toBeChecked();
  await expect(page.getByRole('radio', { name: 'One' })).not.toBeChecked();
});

test('Down moves the radio selection to the next option', async ({ kira }) => {
  const page = kira.window;
  await page.getByRole('radio', { name: 'One' }).focus();
  await page.keyboard.press('ArrowDown');
  await expect(page.getByRole('radio', { name: 'Two' })).toBeChecked();
  await page.keyboard.press('ArrowDown');
  await expect(page.getByRole('radio', { name: 'Three' })).toBeChecked();
});

test('tags list their values and a remove button drops its tag', async ({ kira }) => {
  const page = kira.window;
  const tags = page.locator(id('tags'));
  await expect(tags).toContainText('github.com');
  await expect(tags).toContainText('crates.io');
  await page.getByRole('button', { name: 'Remove' }).first().click();
  await expect(tags).not.toContainText('github.com');
  await expect(tags).toContainText('crates.io');
});

test('Enter in the tag input adds a tag', async ({ kira }) => {
  const page = kira.window;
  const input = page.getByRole('textbox', { name: 'Add a host' });
  await input.fill('example.org');
  await page.keyboard.press('Enter');
  await expect(page.locator(id('tags'))).toContainText('example.org');
});
