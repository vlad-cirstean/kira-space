import { DATA_OP } from '@shared/protocol/dataOps';
import type { ControlSnapshot, PortSnapshot } from '../../ipc/support/types';
import { expect, part, studioTest as test } from '../fixtures';
import { IPC } from '../support/ipcChannels';
import { connectAndExpand, connectionCreateArgs, createConnection } from './support/connect';
import { newConnectionControl } from './support/connectionArgs';
import { diffEditorText, editorText } from './support/editorText';
import { cellText, gridCell, gutterCell } from './support/grid';
import {
  COMPOSITE_PK_COLUMNS,
  COMPOSITE_PK_PATH,
  compositePkConnectAndOpen,
  postgresConnectionSummary,
} from './support/postgresFixture';
import { connectionRow, expandRow, findRow } from './support/tree';
import { expectModifiedLineOnWeb, expectToggledOn } from './support/webOnly';

const RO_CONNECTION_ID = 'conn-mutations-ro';
const RO_CONNECTION_SUMMARY = {
  ...postgresConnectionSummary(RO_CONNECTION_ID, 'Mutations DB (RO)', 'red'),
  readOnly: true,
};
const RO_FIXTURE = compositePkConnectAndOpen(RO_CONNECTION_ID);

const CONNECTION_ID = 'conn-mutations';
const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Mutations DB', 'green');
const FIXTURE = compositePkConnectAndOpen(CONNECTION_ID);

const CONTROL: ControlSnapshot[] = [
  ...newConnectionControl(connectionCreateArgs('Mutations DB'), CONNECTION_SUMMARY),
  ...FIXTURE.control,
  {
    channel: IPC.connectionsCreate,
    args: connectionCreateArgs('Mutations DB (RO)'),
    response: RO_CONNECTION_SUMMARY,
  },
  ...RO_FIXTURE.control,
];

const PORT: PortSnapshot[] = [
  ...FIXTURE.port,
  {
    op: DATA_OP.preview,
    payload: {
      connectionId: CONNECTION_ID,
      path: COMPOSITE_PK_PATH,
      ops: [{ kind: 'insert', values: { tenant_id: '9', entity_id: '1', name: 'inserted row' } }],
    },
    response: {
      kind: 'preview',
      statements: [
        `INSERT INTO "app"."composite_pk" ("tenant_id", "entity_id", "name") VALUES ('9', '1', 'inserted row')`,
      ],
    },
  },
  {
    op: DATA_OP.mutate,
    payload: {
      connectionId: CONNECTION_ID,
      path: COMPOSITE_PK_PATH,
      ops: [
        {
          kind: 'delete',
          key: { tenant_id: '1', entity_id: '2' },
          expect: { tenant_id: '1', entity_id: '2', name: 'tenant 1 / entity 2' },
        },
        {
          kind: 'update',
          key: { tenant_id: '1', entity_id: '1' },
          changes: { name: 'committed value' },
          expect: { name: 'tenant 1 / entity 1' },
        },
      ],
    },
    response: { kind: 'mutate', affectedRows: 2 },
  },
  {
    op: DATA_OP.invalidate,
    payload: { connectionId: CONNECTION_ID, path: COMPOSITE_PK_PATH, scope: 'pages' },
    response: { kind: 'invalidate' },
  },
  {
    op: DATA_OP.read,
    payload: {
      connectionId: CONNECTION_ID,
      path: COMPOSITE_PK_PATH,
      projection: null,
      filter: null,
      sort: null,
      pageSize: 100,
      cursor: { mode: 'offset', offset: 0 },
    },
    response: {
      kind: 'read',
      page: {
        kind: 'tabular',
        columns: COMPOSITE_PK_COLUMNS,
        rows: [
          ['1', '1', 'committed value'],
          ['2', '1', 'tenant 2 / entity 1'],
        ],
        position: {
          offset: 0,
          pageSize: 100,
          hasMore: false,
          nextToken: null,
          prevToken: null,
          strategy: 'keyset',
        },
        truncatedCells: 0,
      },
      source: 'server',
    },
  },
  {
    op: DATA_OP.count,
    payload: { connectionId: CONNECTION_ID, path: COMPOSITE_PK_PATH, filter: null, refresh: false },
    response: { kind: 'count', value: 3, exact: true, stale: false, source: 'server' },
  },
  {
    op: DATA_OP.count,
    payload: { connectionId: CONNECTION_ID, path: COMPOSITE_PK_PATH, filter: null, refresh: false },
    response: { kind: 'count', value: 3, exact: true, stale: true, source: 'cache' },
  },
  {
    op: DATA_OP.count,
    payload: { connectionId: CONNECTION_ID, path: COMPOSITE_PK_PATH, filter: null, refresh: true },
    response: { kind: 'count', value: 2, exact: true, stale: false, source: 'server' },
  },
  {
    op: DATA_OP.mutate,
    payload: {
      connectionId: CONNECTION_ID,
      path: COMPOSITE_PK_PATH,
      ops: [{ kind: 'insert', values: { tenant_id: '1', entity_id: '1', name: 'duplicate key' } }],
    },
    error: {
      code: 'E_QUERY',
      message: 'duplicate key value violates unique constraint "composite_pk_pkey"',
    },
  },
  ...RO_FIXTURE.port,
];

async function editCell(
  page: import('@workbench/testing/ui/driver/api').UiPage,
  row: number,
  column: string,
  value: string,
) {
  await gridCell(page, row, column).dblclick();
  const input = page.locator('[data-testid="grid-cell-input"]');
  await expect(input).toBeVisible();
  await input.fill(value);
  await input.press('Enter');
}

test('mutations — edit, add, delete, preview, commit, discard, read-only guard', async ({
  relaunch,
}) => {
  // Seven scenarios and two connection setups in one test: it hit the 60s default on a CPU-starved
  // runner.
  test.setTimeout(180_000);
  const { window: page, stream } = await relaunch({ control: CONTROL, stream: PORT });

  await connectAndExpand(page, 'Mutations DB');

  const compositeRow = await findRow(page, COMPOSITE_PK_PATH);
  await compositeRow.dblclick();
  const grid = page.locator('[data-testid="data-grid"]');
  await expect(grid).toBeVisible();
  await expect(page.locator('[data-testid="grid-header-cell"][data-column="name"]')).toBeVisible();

  const originalName = await cellText(page, 0, 'name');
  await editCell(page, 0, 'name', 'edited via UI');
  await expect(gridCell(page, 0, 'name')).toHaveAttribute('data-pending', 'true');
  expect(await cellText(page, 0, 'name')).toBe('edited via UI');
  await expect(page.locator('[data-testid="toolbar-commit-changes"]')).toBeVisible();
  await expect(page.locator('[data-testid="toolbar-discard-changes"]')).toBeVisible();

  await page.click('[data-testid="toolbar-preview-command"]');
  const diffPanel = page.locator('[data-testid="preview-command-panel"]');
  await expect(diffPanel).toBeVisible();
  await expectToggledOn(page, diffPanel.locator('[data-testid="preview-command-view-changes"]'));
  const diffItems = diffPanel.locator('[data-testid="pending-diff-item"]');
  await expect(diffItems).toHaveCount(1);
  await expect(diffItems).toHaveAttribute('data-column', 'name');
  expect(await diffEditorText(diffPanel.locator('[data-testid="pending-diff"]'))).toEqual({
    original: originalName,
    modified: 'edited via UI',
  });
  const diffHost = diffPanel.locator('[data-testid="pending-diff"]');
  await expectModifiedLineOnWeb(page, diffHost, 'edited via UI');
  const diffBox = await diffHost.locator(part('diff-editor')).boundingBox();
  expect(diffBox?.height ?? 0).toBeGreaterThan(200);
  await diffPanel.locator('[data-testid="preview-command-view-sql"]').click();
  await expect(diffPanel.locator('[data-testid="pending-diff"]')).toHaveCount(0);
  await page.click('[data-testid="preview-command-close"]');
  await expect(diffPanel).toHaveCount(0);

  await page.click('[data-testid="toolbar-discard-changes"]');
  await expect(page.locator('[data-testid="toolbar-commit-changes"]')).toHaveCount(0);
  expect(await cellText(page, 0, 'name')).toBe(originalName);

  await page.click('[data-testid="toolbar-add-row"]');
  const insertRow = page.locator('[data-testid="grid-row-insert"]');
  await expect(insertRow).toHaveCount(1);
  const insertId = await insertRow.getAttribute('data-insert-id');
  expect(insertId).not.toBeNull();
  const insertInputs = insertRow.locator('[data-testid="grid-cell-insert"]').getByRole('textbox');
  await insertInputs.nth(0).fill('9');
  await insertInputs.nth(1).fill('1');
  await insertInputs.nth(2).fill('inserted row');

  await page.click('[data-testid="toolbar-preview-command"]');
  const previewPanel = page.locator('[data-testid="preview-command-panel"]');
  await expect(previewPanel).toBeVisible();
  await expect(previewPanel.locator(part('editor-host'))).toBeVisible({
    timeout: 10_000,
  });
  const previewText = await editorText(previewPanel);
  expect(previewText).toContain('INSERT INTO');
  expect(previewText).toContain('composite_pk');
  await page.click('[data-testid="preview-command-close"]');
  await expect(previewPanel).toHaveCount(0);

  await page.click('[data-testid="toolbar-discard-changes"]');
  await expect(insertRow).toHaveCount(0);

  await gutterCell(page, 1).click();
  await page.click('[data-testid="toolbar-delete-row"]');
  const deletedRow = page.locator('[data-testid="grid-row"][data-row="1"]');
  await expect(deletedRow).toHaveAttribute('data-pending', 'deleted');

  const countButton = page.locator('[data-testid="toolbar-count"]');
  const countTip = page.locator('[data-slot="tooltip-content"]').first();
  // Move away first, every time, to guarantee a real hover.
  async function hoverCount(): Promise<void> {
    await page.mouse.move(0, 0);
    await countButton.hover();
  }
  await countButton.click();
  await hoverCount();
  await expect(countTip).toContainText(/\d[\d,]* rows in total/, { timeout: 10_000 });
  const countBeforeCommit = (await countTip.textContent())?.match(/[\d,]+ rows in total/)?.[0];
  expect(countBeforeCommit).toBeTruthy();

  const deletedRowName = await cellText(page, 1, 'name');
  await editCell(page, 0, 'name', 'committed value');
  await page.click('[data-testid="toolbar-commit-changes"]');
  await expect(page.locator('[data-testid="toolbar-commit-changes"]')).toHaveCount(0);
  await expect(gridCell(page, 0, 'name')).not.toHaveAttribute('data-pending', 'true');
  await expect(gridCell(page, 0, 'name')).toHaveText('committed value', { timeout: 10_000 });
  const remainingNames = await page
    .locator('[data-testid="grid-cell"][data-column="name"]')
    .allInnerTexts();
  expect(remainingNames).not.toContain(deletedRowName);

  const minted = (await stream.ops()).filter(
    (o) => o.op === DATA_OP.count || o.op === DATA_OP.mutate,
  );
  expect(minted.length).toBeGreaterThan(0);
  expect(minted.every((o) => o.opId === undefined)).toBe(true);

  await hoverCount();
  await expect(countTip).toContainText('Count is stale. Click to refresh', { timeout: 10_000 });
  await expect(countTip).toContainText(`${countBeforeCommit}. Count is stale. Click to refresh`);

  await countButton.click();
  await hoverCount();
  await expect(countTip).not.toContainText('stale', { timeout: 10_000 });
  const countAfterCommit = (await countTip.textContent())?.match(/[\d,]+ rows in total/)?.[0];
  expect(countAfterCommit).not.toBe(countBeforeCommit);

  await page.click('[data-testid="toolbar-add-row"]');
  const dupInsertRow = page.locator('[data-testid="grid-row-insert"]');
  await expect(dupInsertRow).toHaveCount(1);
  const dupInsertInputs = dupInsertRow
    .locator('[data-testid="grid-cell-insert"]')
    .getByRole('textbox');
  await dupInsertInputs.nth(0).fill('1');
  await dupInsertInputs.nth(1).fill('1');
  await dupInsertInputs.nth(2).fill('duplicate key');
  await page.click('[data-testid="toolbar-commit-changes"]');
  const actionError = page.locator('[data-testid="data-action-error"]');
  await expect(actionError).toBeVisible();
  await expect(actionError).toContainText(/duplicate key|unique/i);
  await expect(dupInsertRow).toHaveCount(1); // the staged insert survives the failure
  await page.click('[data-testid="toolbar-discard-changes"]');
  await expect(dupInsertRow).toHaveCount(0);
  await expect(actionError).toHaveCount(0);

  const firstConnRow = connectionRow(page, 'Mutations DB');
  await expect(firstConnRow).toHaveCount(1);
  await firstConnRow.locator('[data-testid="tree-twisty"]').click();

  await createConnection(page, 'postgres', 'Mutations DB (RO)');

  const roConnRow = connectionRow(page, 'Mutations DB (RO)');
  await expect(roConnRow).toBeVisible();
  await roConnRow.click({ button: 'right' });
  await page.click('[data-testid="menu-item-connect"]');
  await expect(roConnRow.locator(part('status-dot'))).toHaveAttribute('data-status', 'connected', {
    timeout: 10_000,
  });
  await roConnRow.locator('[data-testid="tree-twisty"]').click();
  await expandRow(page, 'database:kira_test');
  await expandRow(page, 'database:kira_test/schema:app');
  const roCompositeRow = await findRow(page, COMPOSITE_PK_PATH);
  await roCompositeRow.dblclick();
  await expect(page.locator('[data-testid="grid-header-cell"][data-column="name"]')).toBeVisible();

  for (const testId of ['toolbar-add-row', 'toolbar-delete-row']) {
    await expect(page.locator(`[data-testid="${testId}"]`)).toBeDisabled();
  }
  await expect(page.locator('[data-testid="toolbar-preview-command"]')).toHaveCount(0);
});

const PREVIEW_REFUSED = 'permission denied for table composite_pk';

test('mutations — a preview the server refuses reads as an error', async ({ relaunch }) => {
  const { window: page } = await relaunch({
    control: [
      ...newConnectionControl(connectionCreateArgs('Mutations DB'), CONNECTION_SUMMARY),
      ...FIXTURE.control,
    ],
    stream: [
      ...FIXTURE.port,
      {
        op: DATA_OP.preview,
        payload: {
          connectionId: CONNECTION_ID,
          path: COMPOSITE_PK_PATH,
          ops: [
            {
              kind: 'delete',
              key: { tenant_id: '1', entity_id: '2' },
              expect: { tenant_id: '1', entity_id: '2', name: 'tenant 1 / entity 2' },
            },
          ],
        },
        error: { code: 'E_QUERY', message: PREVIEW_REFUSED },
      },
    ],
  });
  await connectAndExpand(page, 'Mutations DB');
  await (await findRow(page, COMPOSITE_PK_PATH)).dblclick();
  await gutterCell(page, 1).click();
  await page.click('[data-testid="toolbar-delete-row"]');
  await page.click('[data-testid="toolbar-preview-command"]');
  const panel = page.locator('[data-testid="preview-command-panel"]');
  await expect(panel.locator('[data-testid="preview-command-error"]')).toContainText(
    PREVIEW_REFUSED,
  );
  await expect(panel.locator(part('editor-host'))).toHaveCount(0);
});
