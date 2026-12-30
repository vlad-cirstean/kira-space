import { expect, controlsTest as test } from './fixtures';

// The controls page: buttons in every variant and state, marks, surfaces and the disclosure.

const id = (testid: string) => `[data-testid="${testid}"]`;

test('every button variant is drawn with its name and its variant', async ({ kira }) => {
  const page = kira.window;
  for (const variant of [
    'ghost',
    'link',
    'link-meta',
    'toolbar',
    'dialog',
    'dialog-primary',
    'dialog-approve',
    'dialog-deny',
    'dialog-danger',
    'title',
  ]) {
    await expect(page.locator(id(`button-${variant}`))).toHaveText(variant);
    await expect(page.locator(id(`button-${variant}`))).toHaveAttribute('data-variant', variant);
  }
});

test('every button size is drawn with its size', async ({ kira }) => {
  const page = kira.window;
  for (const size of ['icon-sm', 'kira', 'kira-lg', 'kira-icon', 'status', 'touch', 'inline']) {
    await expect(page.locator(id(`button-size-${size}`))).toHaveAttribute('data-size', size);
  }
});

test('a disabled button is disabled and an enabled one is not', async ({ kira }) => {
  const page = kira.window;
  await expect(page.locator(id('button-disabled'))).toBeDisabled();
  await expect(page.locator(id('button-icon'))).toBeEnabled();
});

test('a pending button is disabled while it works', async ({ kira }) => {
  const page = kira.window;
  await expect(page.locator(id('button-pending'))).toBeDisabled();
  await expect(page.locator(id('button-pending'))).toHaveText('Saving');
});

test('badges carry their variant and text', async ({ kira }) => {
  const page = kira.window;
  for (const variant of ['default', 'chip', 'ok', 'warn', 'error', 'info']) {
    await expect(page.locator(id(`badge-${variant}`))).toHaveAttribute('data-variant', variant);
    await expect(page.locator(id(`badge-${variant}`))).toHaveText(variant);
  }
  await expect(page.locator(id('badge-count'))).toHaveText('12');
});

test('a status dot is drawn per tone, the labelled one names itself', async ({ kira }) => {
  const page = kira.window;
  // One per tone, a pulsing and a named one, then one per shape.
  await expect(page.locator(id('status-dot'))).toHaveCount(11);
  await expect(page.getByRole('img', { name: 'Running' })).toHaveCount(1);
});

test('keys, spinners, progress bars and skeletons are drawn', async ({ kira }) => {
  const page = kira.window;
  await expect(page.locator(`${id('kbd')}:has-text("Cmd+K")`)).toHaveCount(1);
  await expect(page.locator(`${id('kbd')}:has-text("Esc")`)).toHaveCount(1);
  // Two bare ones and the running script progress card's.
  await expect(page.locator(id('spinner'))).toHaveCount(3);
  await expect(page.getByRole('status', { name: 'Syncing' })).toHaveCount(1);
  // Three values and the two toned bars.
  await expect(page.locator(id('progress'))).toHaveCount(5);
  await expect(page.locator(id('skeleton'))).toHaveCount(2);
});

test('cards carry their variant', async ({ kira }) => {
  const page = kira.window;
  // The three variants and the three script progress cards.
  await expect(page.locator(id('card'))).toHaveCount(6);
  await expect(page.locator(`${id('card')}[data-variant="section"]`)).toHaveText('section');
});

test('alerts speak as alerts with their text', async ({ kira }) => {
  const page = kira.window;
  await expect(page.getByRole('alert').filter({ hasText: 'warn alert' })).toHaveCount(1);
  await expect(page.getByRole('alert').filter({ hasText: 'Banner strip' })).toHaveCount(1);
});

test('the empty state shows its title, its text and its action', async ({ kira }) => {
  const page = kira.window;
  const empty = page.locator(id('empty-state')).first();
  await expect(empty).toContainText('No tasks yet');
  await expect(empty).toContainText('Create one to start.');
  await expect(empty.locator(id('empty-action'))).toHaveText('New task');
});

test('inline states say what they are', async ({ kira }) => {
  const page = kira.window;
  await expect(page.locator(id('inline-state'))).toContainText(['empty', 'error']);
});

test('a click folds the open disclosure and a second click opens it again', async ({ kira }) => {
  const page = kira.window;
  const body = page.getByText('Hidden until opened');
  await expect(body).toBeVisible();
  await page.locator(id('gallery-disclosure')).click({ position: { x: 20, y: 8 } });
  await expect(body).toHaveCount(0);
  await page.locator(id('gallery-disclosure')).click({ position: { x: 20, y: 8 } });
  await expect(body).toBeVisible();
});

test('the key-value list pairs each key with its value', async ({ kira }) => {
  const page = kira.window;
  const list = page.locator(id('key-value-list')).first();
  await expect(list).toContainText('Name');
  await expect(list).toContainText('kira');
  await expect(list).toContainText('Branch');
});
