import type { ControlSnapshot } from '../../../ipc/support/types';
import { expect, part, type UiLocator, type UiPage } from '../../fixtures';
import { connectFirst } from './connect';
import { gridCell } from './grid';
import { assertTooltipShows } from './tooltip';
import { connectionRow, openRowMenu } from './tree';

interface TreeNodeLike {
  name: string;
  path: string;
  kind: string;
}

/** The path of a captured tree node, so a spec names it as the fixture's adapter did. */
export function capturedPath(snapshots: ControlSnapshot[], name: string, kind?: string): string {
  for (const snap of snapshots) {
    if (snap.channel !== 'kira:tree:children') continue;
    const nodes = (snap.response as { nodes?: TreeNodeLike[] } | undefined)?.nodes ?? [];
    const node = nodes.find((n) => n.name === name && (!kind || n.kind === kind));
    if (node) return node.path;
  }
  throw new Error(`no captured tree node named ${name}`);
}

/** Connects the only connection and checks the server version its status dot names. */
export async function connectAndCheckVersion(page: UiPage, version: RegExp): Promise<void> {
  await connectFirst(page);
  await assertTooltipShows(page, connectionRow(page).locator(part('status-dot')), version);
}

/** Opens the table and filters by the first row's `id` through its cell menu. */
export async function filterByFirstId(
  page: UiPage,
  tableRow: UiLocator,
): Promise<{ idCell: UiLocator; idValue: string }> {
  await tableRow.dblclick();
  await expect(page.locator('[data-testid="data-grid"]')).toBeVisible();
  await expect(page.locator('[data-testid="grid-header-cell"][data-column="id"]')).toBeVisible();
  const idCell = gridCell(page, 0, 'id');
  await expect(idCell).toBeVisible();
  const idValue = (await idCell.innerText()).trim();
  await idCell.click({ button: 'right' });
  await expect(page.locator('[data-testid="context-menu"]')).toBeVisible();
  await page.click('[data-testid="menu-item-filter-by-value"]');
  await expect(page.locator('[data-testid="grid-row"]')).toHaveCount(1, { timeout: 10_000 });
  return { idCell, idValue };
}

/** Runs `SELECT 1` from a console opened on the database row. */
export async function runSelectOne(page: UiPage, dbPath: string): Promise<void> {
  await openRowMenu(page, dbPath);
  await page.click('[data-testid="menu-item-open-console"]');
  const consoleView = page.locator('[data-testid="console-view"]');
  await expect(consoleView).toBeVisible();
  await consoleView.locator(part('editor-lines')).click();
  await page.keyboard.type('SELECT 1;');
  await page.click('[data-testid="console-run-statement"]');
  const results = consoleView.locator('[data-testid="console-result-grid"]');
  await expect(results).toHaveCount(1);
  await expect(results.first()).toContainText('1');
}
