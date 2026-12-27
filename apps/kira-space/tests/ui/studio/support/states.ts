import { clipboard } from '@workbench/testing/ui/driver/ops';
import { expect, part, style, type UiLocator, type UiPage } from '../../fixtures';
import { tokenColour } from '../../support/adeV2';

/**
 * The current match's text takes the background colour: inherited light-grey text sits at about
 * 1.45:1 on its fill. The part is drawn inside the cell.
 */
export async function expectCurrentMatchContrast(page: UiPage): Promise<void> {
  const current = page.locator(part('grid-search-match-current'));
  const cell = page.locator(part('grid-cell')).filter({ has: current });
  expect(await style(cell, 'color')).toBe(tokenColour('bg'));
}

/** A chosen toggle. */
export async function expectToggledOn(toggle: UiLocator): Promise<void> {
  await expect(toggle).toHaveAttribute('data-pressed', 'true');
}

/** The selected cells of a console result. */
export const selectedResultCells = (scope: UiLocator): UiLocator =>
  scope.locator('[data-testid="console-result-cell"][data-selected="true"]');

export async function expectResultCellSelected(cell: UiLocator, selected = true): Promise<void> {
  await expect(cell).toHaveAttribute('data-selected', String(selected));
}

export async function expectCellMasked(cell: UiLocator, masked = true): Promise<void> {
  await expect(cell).toHaveAttribute('data-masked', String(masked));
}

/** A highlighted suggestion states it is selected. */
export async function expectSuggestionFocused(option: UiLocator, focused = true): Promise<void> {
  await expect(option).toHaveAttribute('data-selected', String(focused));
}

/** A paste as one clipboard event, taken from the clipboard. */
export async function pasteIntoEditor(page: UiPage, text: string): Promise<void> {
  await clipboard.write(page, text);
  await page.keyboard.press(process.platform === 'darwin' ? 'Meta+v' : 'Control+v');
}

/** The editor's read-only input. */
export async function expectReadOnlyInput(input: UiLocator): Promise<void> {
  await expect(input).toHaveAttribute('data-readonly', 'true');
}
