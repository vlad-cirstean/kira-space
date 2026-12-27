import { expect, overlayTest as test } from './fixtures';

// Tooltips and toasts of the overlay page: when a tip shows, what it holds, the toast stack.

const id = (testid: string) => `[data-testid="${testid}"]`;

test('hovering a button shows its tip, leaving hides it', async ({ kira }) => {
  const page = kira.window;
  await page.locator(id('gallery-tooltip-0')).hover();
  await expect(page.locator(id('tooltip-text'))).toHaveText('Copy name');
  await page.mouse.move(600, 400);
  await expect(page.locator(id('tooltip-text'))).toHaveCount(0);
});

test('focusing a button by key shows its tip and Escape hides it', async ({ kira }) => {
  const page = kira.window;
  await page.locator(id('gallery-tooltip-1')).focus();
  await expect(page.locator(id('tooltip-text'))).toHaveText('Close');
  await page.keyboard.press('Escape');
  await expect(page.locator(id('tooltip-text'))).toHaveCount(0);
});

test('a tip may hold a longer line', async ({ kira }) => {
  const page = kira.window;
  await page.locator(id('gallery-tooltip-2')).focus();
  await expect(page.locator(id('tooltip-details'))).toHaveText(
    'Downloads new commits without changing files.',
  );
});

test('the toast stack shows each title', async ({ kira }) => {
  const page = kira.window;
  for (const title of ['Copied name', 'Couldn’t save', 'Fetching…', 'Update waiting']) {
    await expect(page.getByText(title)).toBeVisible();
  }
});

test('an error toast shows its description and its action', async ({ kira }) => {
  const page = kira.window;
  await expect(page.getByText('The file is read-only.')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Retry' })).toBeVisible();
});

test('the action closes its toast', async ({ kira }) => {
  const page = kira.window;
  await page.getByText('Update waiting').hover();
  await page.getByRole('button', { name: 'Retry' }).click();
  await expect(page.getByText('Couldn’t save')).toHaveCount(0);
  await expect(page.getByText('Copied name')).toBeVisible();
});
