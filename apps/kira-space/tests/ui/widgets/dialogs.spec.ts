import { expect, overlayTest as test } from './fixtures';

// Dialogs of the overlay page: opening, closing by button and by key, focus in and back out.

const id = (testid: string) => `[data-testid="${testid}"]`;

test('a dialog opens with its title and body', async ({ kira }) => {
  const page = kira.window;
  await expect(page.getByText('Body of the dialog.')).toHaveCount(0);
  await page.locator(id('gallery-dialog-open')).click();
  await expect(page.getByText('Edit connection')).toBeVisible();
  await expect(page.getByText('Body of the dialog.')).toBeVisible();
});

test('the close button closes it', async ({ kira }) => {
  const page = kira.window;
  await page.locator(id('gallery-dialog-open')).click();
  await page.getByRole('button', { name: 'Close' }).click();
  await expect(page.getByText('Body of the dialog.')).toHaveCount(0);
});

test('Escape closes it and focus returns to the button that opened it', async ({ kira }) => {
  const page = kira.window;
  await page.locator(id('gallery-dialog-open')).focus();
  await page.keyboard.press('Enter');
  await expect(page.getByText('Body of the dialog.')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByText('Body of the dialog.')).toHaveCount(0);
  await expect(page.locator(id('gallery-dialog-open'))).toBeFocused();
});

test('Tab never reaches the page behind an open dialog', async ({ kira }) => {
  const page = kira.window;
  await page.locator(id('gallery-dialog-open')).click();
  for (let i = 0; i < 4; i++) {
    await page.keyboard.press('Tab');
    await expect(page.locator(id('gallery-dialog-open'))).not.toBeFocused();
    await expect(page.locator(id('gallery-context-open'))).not.toBeFocused();
  }
});

test('a destructive dialog opens on its close button, so Enter closes it', async ({ kira }) => {
  const page = kira.window;
  await page.locator(id('gallery-dialog-danger-open')).click();
  await expect(page.getByText('Body of the dialog.')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Close' })).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page.getByText('Body of the dialog.')).toHaveCount(0);
  await expect(page.locator(id('gallery-dialog-danger-open'))).toBeFocused();
});
