import type { Page } from '@playwright/test';
import { onWeb } from '@workbench/testing/ui/driver/web';
import type { ControlSnapshot } from '../../ipc/support/types';
import { blurFocused, expect, look, part, studioTest as test } from '../../ui/fixtures';
import { connectFirst, createConnection } from '../../ui/studio/support/connect';
import { mariadbCreateArgs, newConnectionControl } from '../../ui/studio/support/connectionArgs';
import {
  DB_PATH,
  mariadbConnectionSummary,
  orderItemsFixture,
} from '../../ui/studio/support/mariadbFixture';
import { expandRow, openRowMenu } from '../../ui/studio/support/tree';
import { settleFonts } from './support/settle';

const CONNECTION_ID = 'conn-visual-console';
const CONNECTION_SUMMARY = mariadbConnectionSummary(CONNECTION_ID, 'VisualConsole', 'blue');
const FIXTURE = orderItemsFixture(CONNECTION_ID);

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
