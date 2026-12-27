import type { UiLocator } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';

// Element geometry for the approval alignment specs: every check is within 1px.
export const TOL = 1;

export async function box(l: UiLocator) {
  const b = await l.boundingBox();
  if (!b) throw new Error(`no box for ${l}`);
  return b;
}
export const left = async (l: UiLocator) => (await box(l)).x;
export const right = async (l: UiLocator) => {
  const b = await box(l);
  return b.x + b.width;
};
export function near(actual: number, expected: number, what: string) {
  expect(Math.abs(actual - expected), `${what}: ${actual} vs ${expected}`).toBeLessThanOrEqual(TOL);
}

/** A mark states no baseline, so this is the line's middle: these rows centre their items. */
export async function baseline(l: UiLocator): Promise<number> {
  const b = await box(l);
  return b.y + b.height / 2;
}

/** An editor in a dialog box paints no background of its own, so the box shows through. */
export async function expectFlushEditor(editors: UiLocator, margin: UiLocator): Promise<void> {
  for (const editor of await editors.all()) {
    await expect(editor).toHaveCSS('background-color', 'rgba(0, 0, 0, 0)');
  }

  if (await margin.count()) expect((await box(margin)).width).toBeLessThanOrEqual(TOL);
}

/** The terms and definitions of an item's details: the marked halves of each key and value row. */
export function detailColumns(section: UiLocator): { terms: UiLocator; definitions: UiLocator } {
  return {
    terms: section.getByTestId('key-value-term'),
    definitions: section.getByTestId('key-value-definition'),
  };
}

/** A result table's header cells, padding included: `db-mcp-preview-column` is the label inside
 * its cell. */
export function headerCells(scope: UiLocator): UiLocator {
  return scope.getByTestId('db-mcp-preview-column-cell');
}
