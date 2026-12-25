import type { Page } from '@playwright/test';
import { DATA_OP } from '@shared/protocol/dataOps';
import { onWeb } from '@workbench/testing/ui/driver/web';
import type { ControlSnapshot, PortSnapshot } from '../../ipc/support/types';
import { blurFocused, expect, look, part, studioTest as test } from '../../ui/fixtures';
import {
  connectFirst,
  createConnection,
  openConsoleFromMenu,
} from '../../ui/studio/support/connect';
import { mariadbCreateArgs, newConnectionControl } from '../../ui/studio/support/connectionArgs';
import { textPage } from '../../ui/studio/support/consolePages';
import { typeInto } from '../../ui/studio/support/editor';
import {
  DB_PATH,
  mariadbConnectionSummary,
  ORDER_ITEMS_PATH,
  orderItemsFixture,
} from '../../ui/studio/support/mariadbFixture';
import { expandRow, openRowMenu } from '../../ui/studio/support/tree';
import { settleFonts } from './support/settle';

const CONNECTION_ID = 'conn-visual-console';
const CONNECTION_SUMMARY = mariadbConnectionSummary(CONNECTION_ID, 'VisualConsole', 'blue');
const FIXTURE = orderItemsFixture(CONNECTION_ID);

const MISSING_SQL = 'SELECT * FROM missing_table';
const ROWS_SQL = 'SELECT name FROM products';

const PORT: PortSnapshot[] = [
  ...FIXTURE.port,
  {
    op: DATA_OP.execute,
    payload: { connectionId: CONNECTION_ID, path: ORDER_ITEMS_PATH, statements: [MISSING_SQL] },
    error: { code: 'E_QUERY', message: "Table 'kira_test.missing_table' doesn't exist" },
  },
  {
    op: DATA_OP.execute,
    payload: { connectionId: CONNECTION_ID, path: ORDER_ITEMS_PATH, statements: [ROWS_SQL] },
    response: { kind: 'execute', pages: [textPage(['name'], [['anvil'], ['widget']])] },
  },
];

const CONTROL: ControlSnapshot[] = [
  ...newConnectionControl(mariadbCreateArgs('VisualConsole'), CONNECTION_SUMMARY),
  ...FIXTURE.control,
];

async function connectAndExpand(page: Page): Promise<void> {
  await createConnection(page, 'mariadb', 'VisualConsole');

  await connectFirst(page);
  await expandRow(page, '');
}

const SAMPLE_QUERY = [
  '-- order totals by customer',
  'select customer_id, sum(quantity * unit_price) as total',
  'from order_items',
  "where status = 'shipped'",
  'group by customer_id',
  'order by total desc;',
].join('\n');

test('SQL console at rest with syntax-highlighted content (P6)', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: FIXTURE.port });
  await connectAndExpand(page);

  await openRowMenu(page, DB_PATH);
  await page.click('[data-testid="menu-item-open-console"]');
  const view = page.locator('[data-testid="console-view"]');
  await expect(view).toBeVisible();

  await view.locator(part('editor-lines')).click();
  await page.keyboard.type(SAMPLE_QUERY);
  await expect(view.locator(part('editor-lines'))).toContainText('order by total desc');

  // Monaco's caret blink and scrollbar fade are JS-driven, so captures never pair. Blur the editor
  // and mask the scrollbar.
  await blurFocused(page);
  await onWeb(page, (web) => expect(web.locator('.monaco-editor.focused')).toHaveCount(0));
  await settleFonts(page);
  await look(page, 'console.png', {
    mask: [view.locator('.monaco-scrollable-element > .scrollbar.vertical')],
  });
});

async function openTableConsole(page: Page) {
  await connectAndExpand(page);
  await expandRow(page, DB_PATH);
  await openConsoleFromMenu(page, ORDER_ITEMS_PATH);
  const view = page.locator('[data-testid="console-view"]');
  await expect(view).toBeVisible();
  return view;
}

test('SQL console with completions open', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  const view = await openTableConsole(page);

  await typeInto(view, page, 'sel');
  await expect(page.locator(part('suggest-widget')).filter({ visible: true })).toBeVisible();
  await settleFonts(page);
  await look(page, 'console-completion.png', { picture: false });
});

test('SQL console with a failed statement', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  const view = await openTableConsole(page);

  await typeInto(view, page, `${MISSING_SQL};`);
  await page.click('[data-testid="console-run-all"]');
  await expect(view.locator('[data-testid="console-error"]')).toBeVisible();
  await blurFocused(page);
  await settleFonts(page);
  await look(page, 'console-error.png', { picture: false });
});

test('SQL console results with find open', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  const view = await openTableConsole(page);

  await typeInto(view, page, `${ROWS_SQL};`);
  await page.click('[data-testid="console-run-all"]');
  await expect(view.locator('[data-testid="console-result-row"]')).toHaveCount(2);
  await page.click('[data-testid="console-search"]');
  await page.fill('[data-testid="console-search-input"]', 'wid');
  await expect(view.locator('[data-testid="console-search-count"]')).toContainText('1 of 1');
  await settleFonts(page);
  await look(page, 'console-find.png', { picture: false });
});
