import type { ColumnDescriptor } from '@shared/protocol/page';
import type { ControlSnapshot, LogicalPage, PortSnapshot } from '../../ipc/support/types';
import { clipboard, expect, settle, studioTest as test } from '../fixtures';
import { IPC } from '../support/ipcChannels';
import { emitWailsEvent } from '../support/mockRuntime';
import { installClipboardShim } from './support/clipboard';
import { connectFirst } from './support/connect';
import { connectAndExpandControl, readSnapshot } from './support/engineFixture';
import { gridCell } from './support/grid';
import {
  POSTGRES_CAPS,
  postgresConnectionSummary,
  SERVER_VERSION,
} from './support/postgresFixture';
import { tabLocator } from './support/tabs';
import { assertTooltipShows } from './support/tooltip';
import { expandRow, findRow, openRowMenu } from './support/tree';
import { expectCellMasked } from './support/webOnly';

// Mark a column PII from the header menu: the preview masks it and locks editing; turning it off
// restores both.

const CONNECTION_ID = 'conn-mask-preview';
const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Mask Preview DB', 'green');

const ROOT_CHILDREN = [
  { kind: 'database', name: 'kira_test', path: 'database:kira_test', hasChildren: true },
];
const DB_PATH = 'database:kira_test';
const DB_CHILDREN = [
  { kind: 'schema', name: 'app', path: `${DB_PATH}/schema:app`, hasChildren: true },
];
const APP_PATH = `${DB_PATH}/schema:app`;
const CUSTOMERS_PATH = `${APP_PATH}/table:customers`;
const APP_CHILDREN = [
  { kind: 'table', name: 'customers', path: CUSTOMERS_PATH, hasChildren: false, detail: '3 rows' },
];

const CUSTOMERS_COLUMNS: ColumnDescriptor[] = [
  {
    name: 'id',
    dataType: 'integer',
    typeClass: 'number',
    nullable: false,
    isPrimaryKey: true,
    generated: false,
  },
  {
    name: 'email',
    dataType: 'text',
    typeClass: 'text',
    nullable: true,
    isPrimaryKey: false,
    generated: false,
  },
];

const CUSTOMERS_ROWS: (string | null)[][] = [
  ['1', 'maria.gonzalez@acme.example'],
  ['2', null],
  ['3', 'maria.gonzalez@acme.example'],
];

const CUSTOMERS_PAGE: LogicalPage = {
  kind: 'tabular',
  columns: CUSTOMERS_COLUMNS,
  rows: CUSTOMERS_ROWS,
  position: {
    offset: 0,
    pageSize: 100,
    hasMore: false,
    nextToken: null,
    prevToken: null,
    strategy: 'offset',
  },
  truncatedCells: 0,
};

const CUSTOMERS_META = {
  path: `${CUSTOMERS_PATH}`,
  kind: 'table',
  name: 'customers',
  qualifiedName: 'app.customers',
  columns: [
    {
      name: 'id',
      position: 1,
      dataType: 'integer',
      nullable: false,
      defaultExpr: null,
      isPrimaryKey: true,
      comment: null,
    },
    {
      name: 'email',
      position: 2,
      dataType: 'text',
      nullable: true,
      defaultExpr: null,
      isPrimaryKey: false,
      comment: null,
    },
  ],
  primaryKey: ['id'],
  foreignKeys: [],
  referencedBy: [],
  indexes: [],
  rowEstimate: 3,
  comment: null,
};

const NOW = '2026-01-01T00:00:00.000Z';
const EMAIL_RULE = {
  id: 'rule-email-1',
  connectionId: CONNECTION_ID,
  tableName: '*',
  columnName: 'email',
  kind: 'email' as const,
  keepHint: true,
  correlate: true,
  createdAt: NOW,
  updatedAt: NOW,
};

const PORT: PortSnapshot[] = [readSnapshot(CONNECTION_ID, CUSTOMERS_PATH, CUSTOMERS_PAGE)];

/** Connect, expand, open customers, mark email PII; `correlationKey` answers the key fetch. */
function maskPreviewControl(
  correlationKey: Pick<ControlSnapshot, 'response' | 'error'>,
): ControlSnapshot[] {
  return [
    { channel: IPC.connectionsList, response: [CONNECTION_SUMMARY] },
    ...connectAndExpandControl(CONNECTION_ID, SERVER_VERSION, POSTGRES_CAPS, [
      { path: '', children: ROOT_CHILDREN },
      { path: DB_PATH, children: DB_CHILDREN },
      { path: APP_PATH, children: APP_CHILDREN },
    ]),
    {
      channel: IPC.treeDescribe,
      args: { connectionId: CONNECTION_ID, path: CUSTOMERS_PATH, refresh: false, tabId: null },
      response: { meta: CUSTOMERS_META, source: 'server' },
    },
    { channel: IPC.maskRulesList, args: { connectionId: CONNECTION_ID }, response: [] },
    {
      channel: IPC.maskRulesList,
      args: { connectionId: CONNECTION_ID },
      response: [EMAIL_RULE],
    },
    {
      channel: IPC.maskRulesUpsert,
      args: {
        connectionId: CONNECTION_ID,
        fields: {
          tableName: '*',
          columnName: 'email',
          kind: 'email',
          keepHint: true,
          correlate: true,
        },
      },
      response: EMAIL_RULE,
    },
    {
      channel: IPC.maskRulesCorrelationKey,
      args: { connectionId: CONNECTION_ID },
      ...correlationKey,
    },
  ];
}

test('grid mask preview — mark a column PII, preview masks and locks editing, then unmasks', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({
    control: maskPreviewControl({ response: '' }),
    stream: PORT,
  });

  await connectFirst(page, 'Mask Preview DB');
  await expandRow(page, '');
  await expandRow(page, DB_PATH);
  await expandRow(page, APP_PATH);

  const tableRow = await findRow(page, CUSTOMERS_PATH);
  await tableRow.dblclick();
  const grid = page.locator('[data-testid="data-grid"]');
  await expect(grid).toBeVisible();
  await expect(gridCell(page, 0, 'email')).toHaveText('maria.gonzalez@acme.example');

  await expect(page.locator('[data-testid="toolbar-mask-preview"]')).toHaveCount(0);

  await page.click('[data-testid="grid-header-cell"][data-column="email"]', { button: 'right' });
  await expect(page.locator('[data-testid="context-menu"]')).toBeVisible();
  await page.locator('[data-testid="menu-item-mark-pii"]').hover();
  await expect(page.locator('[data-testid="context-submenu"]')).toBeVisible();
  await page.click('[data-testid="menu-item-mask-email"]');
  await expect(page.locator('[data-testid="context-menu"]')).toHaveCount(0);

  const toggle = page.locator('[data-testid="toolbar-mask-preview"]');
  await expect(toggle).toBeVisible();
  await expect(toggle).toHaveAttribute('aria-pressed', 'true');
  await expect(gridCell(page, 0, 'email')).toHaveText('m•••••••••••••@acme.example');
  await expectCellMasked(page, gridCell(page, 0, 'email'));
  await expect(gridCell(page, 1, 'email')).toHaveText('NULL');
  await expect(page.locator('[data-testid="mask-preview-strip"]')).toBeVisible();
  await expect(page.locator('[data-testid="grid-writable-badge"]')).toHaveText('Read-only');

  await expect(page.locator('[data-testid="toolbar-add-row"]')).toBeDisabled();
  const deleteRow = page.locator('[data-testid="toolbar-delete-row"]');
  await expect(deleteRow).toBeDisabled();
  await assertTooltipShows(page, deleteRow, 'Values are masked', 1_000, true);
  await gridCell(page, 0, 'email').click();
  const panel = page.locator('[data-testid="cell-editor-panel"]');
  await expect(panel).toHaveAttribute('data-read-only-reason', 'masked');
  await gridCell(page, 0, 'email').dblclick();
  await expect(page.locator('[data-testid="grid-cell-input"]')).toHaveCount(0);

  await toggle.click();
  await expect(toggle).toHaveAttribute('aria-pressed', 'false');
  await expect(gridCell(page, 0, 'email')).toHaveText('maria.gonzalez@acme.example');
  await expectCellMasked(page, gridCell(page, 0, 'email'), false);
  await expect(page.locator('[data-testid="mask-preview-strip"]')).toHaveCount(0);
  await expect(page.locator('[data-testid="grid-writable-badge"]')).toHaveText('Read-write');
  await expect(page.locator('[data-testid="toolbar-add-row"]')).toBeEnabled();
  await gridCell(page, 0, 'email').click();
  await expect(panel).not.toHaveAttribute('data-read-only-reason');

  await toggle.click();
  await expect(toggle).toHaveAttribute('aria-pressed', 'true');
  await expect(gridCell(page, 0, 'email')).toHaveText('m•••••••••••••@acme.example');

  const customersTabId = await page
    .locator('[data-testid="tab"]')
    .first()
    .getAttribute('data-tab-id');
  if (!customersTabId) throw new Error('expected the customers tab to have an id');

  await openRowMenu(page, CUSTOMERS_PATH);
  await page.click('[data-testid="menu-item-open-console"]');
  await expect(page.locator('[data-testid="tab"]')).toHaveCount(2);
  await expect(page.locator('[data-testid="data-grid"]')).toHaveCount(0);

  await tabLocator(page, customersTabId).click();
  await expect(grid).toBeVisible();
  await expect(toggle).toHaveAttribute('aria-pressed', 'true');
  await expect(gridCell(page, 0, 'email')).toHaveText('m•••••••••••••@acme.example');
  await expectCellMasked(page, gridCell(page, 0, 'email'));
  await expect(page.locator('[data-testid="grid-writable-badge"]')).toHaveText('Read-only');
});

test('grid mask preview — turns itself back off when the correlation key fetch fails', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({
    control: maskPreviewControl({
      error: { code: 'E_INTERNAL', message: 'key store unavailable' },
    }),
    stream: PORT,
  });

  await connectFirst(page, 'Mask Preview DB');
  await expandRow(page, '');
  await expandRow(page, DB_PATH);
  await expandRow(page, APP_PATH);

  const tableRow = await findRow(page, CUSTOMERS_PATH);
  await tableRow.dblclick();
  const grid = page.locator('[data-testid="data-grid"]');
  await expect(grid).toBeVisible();
  await expect(gridCell(page, 0, 'email')).toHaveText('maria.gonzalez@acme.example');

  await page.click('[data-testid="grid-header-cell"][data-column="email"]', { button: 'right' });
  await expect(page.locator('[data-testid="context-menu"]')).toBeVisible();
  await page.locator('[data-testid="menu-item-mark-pii"]').hover();
  await expect(page.locator('[data-testid="context-submenu"]')).toBeVisible();
  await page.click('[data-testid="menu-item-mask-email"]');
  await expect(page.locator('[data-testid="context-menu"]')).toHaveCount(0);

  const toggle = page.locator('[data-testid="toolbar-mask-preview"]');
  await expect(toggle).toBeVisible();
  await expect(toggle).toHaveAttribute('aria-pressed', 'false');
  await expect(gridCell(page, 0, 'email')).toHaveText('maria.gonzalez@acme.example');
  await expectCellMasked(page, gridCell(page, 0, 'email'), false);
  await expect(page.locator('[data-testid="grid-writable-badge"]')).toHaveText('Read-write');
  await expect(page.locator('[data-testid="data-action-error"]')).toBeVisible();
});

const ID_FIELDS = {
  tableName: '*',
  columnName: 'id',
  kind: 'text' as const,
  keepHint: true,
  correlate: true,
};

/** Opens customers with the preview on, its email column marked. */
async function openMasked(page: import('@workbench/testing/ui/driver/api').UiPage): Promise<void> {
  await connectFirst(page, 'Mask Preview DB');
  await expandRow(page, '');
  await expandRow(page, DB_PATH);
  await expandRow(page, APP_PATH);
  await (await findRow(page, CUSTOMERS_PATH)).dblclick();
  await expect(gridCell(page, 0, 'email')).toHaveText('maria.gonzalez@acme.example');
  await markColumn(page, 'email', 'mask-email');
  await expect(gridCell(page, 0, 'email')).toHaveText('m•••••••••••••@acme.example');
}

async function markColumn(
  page: import('@workbench/testing/ui/driver/api').UiPage,
  column: string,
  item: string,
): Promise<void> {
  await page.click(`[data-testid="grid-header-cell"][data-column="${column}"]`, {
    button: 'right',
  });
  await page.locator('[data-testid="menu-item-mark-pii"]').hover();
  await page.click(`[data-testid="menu-item-${item}"]`);
  await expect(page.locator('[data-testid="context-menu"]')).toHaveCount(0);
}

test('grid mask preview — a rule that cannot be saved leaves the masks on', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({
    control: [
      ...maskPreviewControl({ response: '' }),
      {
        channel: IPC.maskRulesUpsert,
        args: { connectionId: CONNECTION_ID, fields: ID_FIELDS },
        error: { code: 'E_INTERNAL', message: 'backend busy' },
      },
    ],
    stream: PORT,
  });
  await openMasked(page);

  await markColumn(page, 'id', 'mask-text');
  await settle(page, 'nothing may happen: the failed call must not unmask within this window', 300);
  await expect(page.locator('[data-testid="toolbar-mask-preview"]')).toHaveAttribute(
    'aria-pressed',
    'true',
  );
  await expect(gridCell(page, 0, 'email')).toHaveText('m•••••••••••••@acme.example');
});

test('grid mask preview — a rule added in another window masks the column it names', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({
    control: maskPreviewControl({ response: '' }),
    stream: PORT,
  });
  await installClipboardShim(page);
  await openMasked(page);
  await expect(gridCell(page, 0, 'id')).toHaveText('1');

  await emitWailsEvent(page, IPC.maskRulesChanged, {
    connectionId: CONNECTION_ID,
    rules: [
      EMAIL_RULE,
      { ...EMAIL_RULE, ...ID_FIELDS, id: 'rule-id-1', kind: 'redact', keepHint: false },
    ],
    keyRegenerated: false,
  });

  await expect(gridCell(page, 0, 'id')).not.toHaveText('1');
  const shown = await gridCell(page, 0, 'id').innerText();
  await gridCell(page, 0, 'id').click({ button: 'right' });
  await page.click('[data-testid="menu-item-copy"]');
  await expect.poll(() => clipboard.read(page)).toBe(shown);
});
