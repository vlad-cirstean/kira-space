import { expect, style, overlayTest as test, type UiPage } from './fixtures';

// The menu of the overlay page: opening, rows, the keys that move and close it.

const id = (testid: string) => `[data-testid="${testid}"]`;
const open = async (page: UiPage) => {
  await page.locator(id('gallery-context-open')).click();
  await expect(page.locator(id('menu-item-open')).last()).toBeVisible();
};

test('the menu lists its rows and a click on the button opens it', async ({ kira }) => {
  const page = kira.window;
  await open(page);
  for (const row of ['open', 'rename', 'locked', 'hidden', 'sizes', 'copy']) {
    await expect(page.locator(id(`menu-item-${row}`))).toHaveCount(1);
  }
});

test('the menu is drawn on a surface of its own', async ({ kira }) => {
  const page = kira.window;
  await open(page);
  await expect
    .poll(() => style(page.getByRole('menu').last(), 'background-color'))
    .not.toBe('rgba(0, 0, 0, 0)');
});

test('a disabled row is marked disabled', async ({ kira }) => {
  const page = kira.window;
  await open(page);
  await expect(page.locator(id('menu-item-locked')).last()).toHaveAttribute(
    'aria-disabled',
    'true',
  );
});

test('Down walks the rows and skips the disabled one', async ({ kira }) => {
  const page = kira.window;
  await open(page);
  await page.keyboard.press('ArrowDown');
  await expect(page.locator(id('menu-item-open')).last()).toHaveAttribute('data-highlighted', '');
  await page.keyboard.press('ArrowDown');
  await expect(page.locator(id('menu-item-rename')).last()).toHaveAttribute('data-highlighted', '');
  await page.keyboard.press('ArrowDown');
  await expect(page.locator(id('menu-item-hidden')).last()).toHaveAttribute('data-highlighted', '');
});

test('Enter runs the highlighted row, closes the menu and returns focus to the button', async ({
  kira,
}) => {
  const page = kira.window;
  await open(page);
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Enter');
  await expect(page.locator(id('menu-item-open'))).toHaveCount(0);
  await expect(page.locator(id('gallery-context-open'))).toBeFocused();
});

test('Escape closes the menu and returns focus to the button', async ({ kira }) => {
  const page = kira.window;
  await open(page);
  await page.keyboard.press('Escape');
  await expect(page.locator(id('menu-item-open'))).toHaveCount(0);
  await expect(page.locator(id('gallery-context-open'))).toBeFocused();
});

test('a checkbox row flips and shows its state when the menu opens again', async ({ kira }) => {
  const page = kira.window;
  await open(page);
  await expect(page.locator(id('menu-item-hidden')).last()).toHaveAttribute('aria-checked', 'true');
  await page.locator(id('menu-item-hidden')).last().click();
  await open(page);
  await expect(page.locator(id('menu-item-hidden')).last()).toHaveAttribute(
    'aria-checked',
    'false',
  );
});

test('a radio row selects its option and the others clear', async ({ kira }) => {
  const page = kira.window;
  await open(page);
  await expect(page.getByRole('menuitemradio', { name: 'Name' })).toHaveAttribute(
    'aria-checked',
    'true',
  );
  await page.getByRole('menuitemradio', { name: 'Colour' }).click();
  await open(page);
  await expect(page.getByRole('menuitemradio', { name: 'Colour' })).toHaveAttribute(
    'aria-checked',
    'true',
  );
  await expect(page.getByRole('menuitemradio', { name: 'Name' })).toHaveAttribute(
    'aria-checked',
    'false',
  );
});

test('Right opens a submenu, Left closes it and keeps the menu, Escape closes all', async ({
  kira,
}) => {
  const page = kira.window;
  await open(page);
  await page.locator(id('menu-item-copy')).last().focus();
  await page.keyboard.press('ArrowRight');
  await expect(page.getByRole('menuitem', { name: 'JSON' })).toBeVisible();
  await page.keyboard.press('ArrowLeft');
  await expect(page.getByRole('menuitem', { name: 'JSON' })).toHaveCount(0);
  await expect(page.locator(id('menu-item-open'))).toHaveCount(1);
  await page.keyboard.press('ArrowRight');
  await expect(page.getByRole('menuitem', { name: 'JSON' })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.locator(id('menu-item-open'))).toHaveCount(0);
  await expect(page.getByRole('menuitem', { name: 'JSON' })).toHaveCount(0);
});

test('End in a long menu scrolls its last row into view', async ({ kira }) => {
  const page = kira.window;
  await page.locator(id('gallery-long-menu-open')).click();
  const last = page.locator(id('menu-item-long-60'));
  await expect(page.locator(id('menu-item-long-1'))).toBeInViewport();
  await expect(last).not.toBeInViewport();
  await page.keyboard.press('End');
  await expect(last).toBeInViewport();
});
