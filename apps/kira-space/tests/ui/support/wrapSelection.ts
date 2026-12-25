import { expect, type UiLocator, type UiPage } from '../fixtures';

/** Selects `cd` of `ab cd` in a plain field, then types a bracket and a quote over it: each wraps
 * the selection, which stays on `cd`. */
export async function expectWrapsSelection(page: UiPage, field: UiLocator): Promise<void> {
  await field.fill('ab cd');
  await page.keyboard.press('Shift+ArrowLeft');
  await page.keyboard.press('Shift+ArrowLeft');
  await page.keyboard.type('(');
  await expect(field).toHaveValue('ab (cd)');
  await page.keyboard.type('"');
  await expect(field).toHaveValue('ab ("cd")');
}
