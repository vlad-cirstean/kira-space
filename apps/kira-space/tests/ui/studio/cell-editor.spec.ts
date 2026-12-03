import { DATA_OP } from '@shared/protocol/dataOps';
import type { ColumnDescriptor } from '@shared/protocol/page';
import type { ControlSnapshot, PortSnapshot } from '../../ipc/support/types';
import { expect, studioTest as test } from '../fixtures';
import { contract } from '../support/contract';
import { IPC } from '../support/ipcChannels';
import type { ControlLogEntry } from '../support/mockRuntime';
import {
  FORMATS_COLUMNS,
  FORMATS_DEFINITION_WITHOUT_PATH,
  FORMATS_ROWS,
  NESTED_JSON_COLUMNS,
  NESTED_JSON_ROWS,
  NULLS_AND_UNICODE_COLUMNS,
  NULLS_AND_UNICODE_ROWS,
  NULLS_AND_UNICODE_TRUNCATED_CELLS,
  NULLS_AND_UNICODE_TRUNCATED_ROWS,
  SELECT_1_AS_X_COLUMNS,
  SELECT_1_AS_X_ROWS,
  WIDE_TABLE_COLUMNS,
  WIDE_TABLE_ROWS,
} from './support/cellEditorCaptures';
import { primaryChord } from './support/chord';
import { connectionCreateArgs, createConnection } from './support/connect';
import { diffEditorText, editorText as sharedEditorText } from './support/editorText';
import { gridCell, gridCellSelector, gridScroller } from './support/grid';
import type { SeenPortRequest } from './support/mockStream';
import {
  APP_PATH,
  connectAndExpandControl,
  DB_PATH,
  postgresConnectionSummary,
} from './support/postgresFixture';
import { connectionRow, expandRow, findRow, openRowMenu, settleFrames } from './support/tree';

// Real captures of app.formats, app.wide_table, app.nulls_and_unicode and app.nested_json. Keyboard/DOM-driven
// CodeMirror and Vue behaviour: format autodetection, beautify, override, timestamp/hex/base64 panes, staging, tab ownership.
//
// Zero-ops invariant (scenario 10): `control.log()`/`stream.ops()` record every call the mocks answered; the editor-only
// interactions must not grow either log.
//
// Scenario 12 does not relaunch: `relaunch()` opens a fresh browser context, so "nothing selected after relaunch" holds by
// construction and proves nothing.
//
// app.nulls_and_unicode's oversized row (1 MB text, 256 KB bytea) arrives already truncated to 65536 characters per cell
// with `truncatedCells: 2`: the "64 KB" badge in scenario 7 is the adapter's own truncation.
//
// Mock gaps this file needed:
//   - Per-cell truncation marker (`isTruncated`/`chunk.truncated` bitset): `LogicalTabularPage.truncatedRows`
//     (tests/ipc/support/types.ts) and `encodeChunk`'s second argument.
//   - Local vs UTC readings only differ off a UTC host zone (this sandbox clock is UTC):
//     `RelaunchOptions.timezoneId` (tests/ui/fixtures.ts) pins a non-UTC zone.

// CodeMirror binds selectAll to "Mod-a" (Cmd on macOS, Ctrl elsewhere); a literal 'Control+A' no-ops on macOS and typed text
// inserts instead of replacing.
const SELECT_ALL = process.platform === 'darwin' ? 'Meta+A' : 'Control+A';

const FORMATS_PATH = `${APP_PATH}/table:formats`;
const WIDE_PATH = `${APP_PATH}/table:wide_table`;
const NULLS_PATH = `${APP_PATH}/table:nulls_and_unicode`;
const NESTED_PATH = `${APP_PATH}/table:nested_json`;

const PAGE_POSITION = {
  offset: 0,
  pageSize: 100,
  hasMore: false,
  nextToken: null,
  prevToken: null,
  strategy: 'keyset' as const,
};

const TABLE_FIXTURES: Record<
  string,
  {
    columns: ColumnDescriptor[];
    rows: (string | null)[][];
    truncatedCells: number;
    truncatedRows?: number[][];
  }
> = {
  [FORMATS_PATH]: { columns: FORMATS_COLUMNS, rows: FORMATS_ROWS, truncatedCells: 0 },
  [WIDE_PATH]: { columns: WIDE_TABLE_COLUMNS, rows: WIDE_TABLE_ROWS, truncatedCells: 0 },
  [NULLS_PATH]: {
    columns: NULLS_AND_UNICODE_COLUMNS,
    rows: NULLS_AND_UNICODE_ROWS,
    truncatedCells: NULLS_AND_UNICODE_TRUNCATED_CELLS,
    truncatedRows: NULLS_AND_UNICODE_TRUNCATED_ROWS,
  },
  [NESTED_PATH]: { columns: NESTED_JSON_COLUMNS, rows: NESTED_JSON_ROWS, truncatedCells: 0 },
};

function tableReadsFor(connectionId: string, paths: string[]): PortSnapshot[] {
  return paths.map((path) => {
    const fx = TABLE_FIXTURES[path];
    return {
      op: DATA_OP.read,
      payload: {
        connectionId,
        path,
        projection: null,
        filter: null,
        sort: null,
        pageSize: 100,
        cursor: { mode: 'offset', offset: 0 },
      },
      response: {
        kind: 'read' as const,
        page: {
          kind: 'tabular' as const,
          columns: fx.columns,
          rows: fx.rows,
          position: PAGE_POSITION,
          truncatedCells: fx.truncatedCells,
          truncatedRows: fx.truncatedRows,
        },
        source: 'server' as const,
      },
    };
  });
}

async function cellText(
  page: import('@playwright/test').Page,
  row: number,
  column: string,
): Promise<string> {
  return (await gridCell(page, row, column)).innerText();
}

async function selectCell(
  page: import('@playwright/test').Page,
  row: number,
  column: string,
): Promise<void> {
  await gridCell(page, row, column).click();
}

// The grid virtualizes columns: a column outside the viewport has no DOM node, so scroll it into view before selecting it.
// Poll the data cell, not the header cell: SlickGrid builds every header cell regardless of scroll position, so a header
// locator count is never 0 and the scroll loop would never run. `row` names the row whose cell must exist.
async function scrollColumnIntoView(
  page: import('@playwright/test').Page,
  column: string,
  row = 0,
): Promise<void> {
  const grid = gridScroller(page);
  const target = page.locator(gridCellSelector(row, column));
  if ((await target.count()) === 0) {
    await grid.evaluate((el) => {
      el.scrollLeft = 0;
    });
    await settleFrames(page);
    for (let i = 0; i < 80; i++) {
      if ((await target.count()) > 0) break;
      const atEnd = await grid.evaluate(
        (el) => el.scrollLeft + el.clientWidth >= el.scrollWidth - 1,
      );
      if (atEnd) break;
      await grid.evaluate((el) => {
        el.scrollLeft += Math.max(200, el.clientWidth);
      });
      await settleFrames(page);
    }
    if ((await target.count()) === 0) {
      await grid.evaluate((el) => {
        el.scrollLeft = el.scrollWidth;
      });
      await settleFrames(page);
    }
  }
  await settleFrames(page);
}

// Monaco virtualises lines: read the encoded pane via its `data-kira-editor-text` hook (`sharedEditorText`,
// tests/ui/support/editorText.ts), not the rendered subset in `.view-lines`.
async function editorText(page: import('@playwright/test').Page): Promise<string> {
  return sharedEditorText(page.locator('[data-testid="cell-editor-panel"]'));
}

async function kindOf(page: import('@playwright/test').Page, row: number): Promise<string> {
  return cellText(page, row, 'kind');
}

/** The format picker is an app-drawn menu: opens the trigger and clicks the row for 'auto' or a CellFormat key. */
async function selectFormat(page: import('@playwright/test').Page, format: string): Promise<void> {
  await page.click('[data-testid="cell-editor-format"]');
  await page.click(`[data-testid="menu-item-format-${format}"]`);
}

/** `json-invalid` is the only fixture kind whose expected detection differs from its own name. */
// // uuid and url are not detected formats: their sample rows detect as plain text.
function expectedFormatFor(kind: string): string {
  if (kind === 'json-invalid') return 'json';
  if (kind === 'uuid' || kind === 'url') return 'text';
  return kind;
}

async function fillConnectionDialog(
  page: import('@playwright/test').Page,
  opts: { name: string; color: string; readOnly?: boolean },
): Promise<void> {
  // Colour and read-only live in the file: the canned Create response carries them.
  await createConnection(page, 'postgres', opts.name);
}

/**
 * Fills, saves, connects (via the tree's root row) and expands down to `app`: boilerplate for a spec's first connection.
 * A second connection needs different menu handling (two rows share `data-path=""`) and is written inline.
 */
async function connectAndExpand(
  page: import('@playwright/test').Page,
  opts: { name: string; color: string; readOnly?: boolean },
): Promise<void> {
  await fillConnectionDialog(page, opts);
  const connRow = connectionRow(page, opts.name);
  await expect(connRow).toBeVisible();
  await openRowMenu(page, '');
  await page.click('[data-testid="menu-item-connect"]');
  await expect(connRow.locator('.status-dot')).toHaveAttribute('data-status', 'connected', {
    timeout: 10_000,
  });
  await expandRow(page, '');
  await expandRow(page, DB_PATH);
  await expandRow(page, APP_PATH);
}

function controlOpsFor(entries: ControlLogEntry[], connectionId: string): number {
  return entries.filter(
    (e) => (e.args as { connectionId?: string } | undefined)?.connectionId === connectionId,
  ).length;
}

function streamOpsFor(entries: SeenPortRequest[], connectionId: string): number {
  return entries.filter(
    (e) => (e.payload as { connectionId?: string } | undefined)?.connectionId === connectionId,
  ).length;
}

const CONNECTION_ID = 'conn-cell-editor';
const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Cell Editor DB', 'green');
const RO_CONNECTION_ID = 'conn-cell-editor-ro';
const RO_CONNECTION_SUMMARY = {
  ...postgresConnectionSummary(RO_CONNECTION_ID, 'Cell Editor DB (RO)', 'red'),
  readOnly: true,
};

const CONTROL_1: ControlSnapshot[] = [
  { channel: IPC.connectionsList, response: [] },
  {
    channel: IPC.connectionsCreate,
    args: connectionCreateArgs('Cell Editor DB', 'green'),
    response: CONNECTION_SUMMARY,
  },
  ...connectAndExpandControl(CONNECTION_ID),
  {
    channel: IPC.connectionsCreate,
    args: connectionCreateArgs('Cell Editor DB (RO)', 'red'),
    response: RO_CONNECTION_SUMMARY,
  },
  ...connectAndExpandControl(RO_CONNECTION_ID),
];

const PORT_1: PortSnapshot[] = [
  ...tableReadsFor(CONNECTION_ID, [FORMATS_PATH, NESTED_PATH, WIDE_PATH, NULLS_PATH]),
  ...tableReadsFor(RO_CONNECTION_ID, [FORMATS_PATH]),
];

test('cell editor — autodetect, beautify, override, NULL/empty/truncated, read-only', async ({
  relaunch,
  consoleErrors,
}) => {
  // One long scenario (~30s idle); the 60s default leaves no headroom under CPU contention.
  test.setTimeout(120_000);
  //   // Fixed non-UTC zone: the "local reading is not UTC" assertion needs Local and UTC to differ.
  const {
    window: page,
    control,
    stream,
  } = await relaunch({
    control: CONTROL_1,
    stream: PORT_1,
    timezoneId: 'America/New_York',
  });

  await connectAndExpand(page, { name: 'Cell Editor DB', color: 'green' });

  const formatsRow = await findRow(page, FORMATS_PATH);
  await formatsRow.dblclick();
  const grid = page.locator('[data-testid="data-grid"]');
  await expect(grid).toBeVisible();
  await expect(
    page.locator('[data-testid="grid-header-cell"][data-column="sample"]'),
  ).toBeVisible();
  const panel = page.locator('[data-testid="cell-editor-panel"]');

  // --- scenario 1: populate --------------------------------------------------------------
  await selectCell(page, 0, 'sample');
  await panel.waitFor();
  const tabId = (await panel.getAttribute('data-cell-key'))?.split(':')[0] ?? '';
  expect(tabId).not.toBe('');
  await expect(panel).toHaveAttribute('data-cell-key', `${tabId}:0:sample`);
  await expect(panel).toHaveAttribute('data-detected', expectedFormatFor(await kindOf(page, 0)));
  await expect(page.locator('[data-testid="cell-editor-target"]')).toContainText('formats.sample');
  await expect(page.locator('[data-testid="cell-editor-target"]')).toContainText('row 1');
  expect(await editorText(page)).toBe(await cellText(page, 0, 'sample'));

  //   // The dock boundary still renders after .cell-dock's border-top gave way to PanelSplitter's `divider` prop.
  await expect
    .poll(() => page.locator('.cell-splitter').evaluate((el) => getComputedStyle(el).boxShadow))
    .not.toBe('none');

  //   // --- scenario 1b: search over the cell's value (often a large JSON blob) via ResponsePane's find bar ---
  await page.click('[data-testid="cell-editor-search-toggle"]');
  const findBar = panel.locator('[data-testid="http-find-bar"]');
  await expect(findBar).toBeVisible();
  await page.fill('[data-testid="http-find-input"]', 'tags');
  await expect(panel.locator('[data-testid="http-find-count"]')).toContainText('1 of 1');
  await expect(
    page.locator('[data-testid="cell-editor-encoded"] .kira-ed-find-match-current'),
  ).toHaveCount(1);
  await page.keyboard.press('Escape');
  await expect(findBar).toHaveCount(0);
  await expect(page.locator('[data-testid="cell-editor-search-toggle"]')).toHaveAttribute(
    'aria-pressed',
    'false',
  );

  // --- scenario 2: every format, read out of the fixture's own `kind` column -------------
  for (let row = 0; row < 13; row++) {
    const kind = await kindOf(page, row);
    await selectCell(page, row, 'sample');
    await expect(panel).toHaveAttribute('data-cell-key', `${tabId}:${row}:sample`);
    await expect(panel, `row ${row} (kind=${kind})`).toHaveAttribute(
      'data-detected',
      expectedFormatFor(kind),
    );
  }

  // --- scenario 3: type-driven detection --------------------------------------------------
  const nestedRow = await findRow(page, NESTED_PATH);
  await nestedRow.dblclick();
  await expect(page.locator('[data-testid="grid-header-cell"][data-column="data"]')).toBeVisible();
  await selectCell(page, 0, 'data');
  await expect(panel).toHaveAttribute('data-detected', 'json');

  const wideRow = await findRow(page, WIDE_PATH);
  await wideRow.dblclick();
  await scrollColumnIntoView(page, 'uuid_a');
  await expect(
    page.locator('[data-testid="grid-header-cell"][data-column="uuid_a"]'),
  ).toBeVisible();
  await selectCell(page, 0, 'uuid_a');
  //   // A uuid column's value detects as text, like any string type_class column with no distinguishing shape.
  await expect(panel).toHaveAttribute('data-detected', 'text');
  await scrollColumnIntoView(page, 'ts_a');
  await selectCell(page, 0, 'ts_a');
  await expect(panel).toHaveAttribute('data-detected', 'iso8601');
  //   // An iso8601-detected value gets a row (under the header, local first) with its UTC and local translation,
  //   // letter month abbreviations (e.g. JAN).
  await expect(page.locator('[data-testid="cell-editor-timestamp-utc"]')).toContainText('UTC');
  await expect(page.locator('[data-testid="cell-editor-timestamp-utc"]')).toContainText(
    /[A-Z]{3} \d{2} \d{4}/,
  );
  await expect(page.locator('[data-testid="cell-editor-timestamp-local"]')).not.toContainText(
    'UTC',
  );
  await scrollColumnIntoView(page, 'bytea_a');
  await selectCell(page, 0, 'bytea_a');
  await expect(panel).toHaveAttribute('data-detected', 'hex');
  await expect(page.locator('[data-testid="cell-editor-status"]')).toContainText('8 B of data');
  await scrollColumnIntoView(page, 'int_a');
  await selectCell(page, 0, 'int_a');
  await expect(panel).toHaveAttribute('data-detected', 'text');

  //   // --- back to formats (reactivates the original tab: same connectionId+path) ------
  await formatsRow.dblclick();
  await expect(
    page.locator('[data-testid="grid-header-cell"][data-column="sample"]'),
  ).toBeVisible();
  await expect(page.locator(`[data-testid="tab"][data-tab-id="${tabId}"]`)).toHaveAttribute(
    'data-active',
    'true',
  );

  // --- scenario 4: beautify ---------------------------------------------------------------
  const jsonRow = 0; // formats row 0 is the 'json' sample (fixture insertion order)
  expect(await kindOf(page, jsonRow)).toBe('json');
  await selectCell(page, jsonRow, 'sample');
  await expect(panel).toHaveAttribute('data-detected', 'json');
  const storedJson = await cellText(page, jsonRow, 'sample');

  await page.click('[data-testid="cell-editor-beautify-indented"]');
  await expect(panel).toHaveAttribute('data-formatted', 'indented');
  expect((await editorText(page)).split('\n').length).toBeGreaterThan(1);
  await expect(page.locator('[data-testid="cell-editor-beautify-reset"]')).toBeEnabled();

  await page.click('[data-testid="cell-editor-beautify-compact"]');
  await expect(panel).toHaveAttribute('data-formatted', 'compact');
  expect((await editorText(page)).split('\n').length).toBe(1);

  await page.click('[data-testid="cell-editor-beautify-reset"]');
  await expect(panel).toHaveAttribute('data-formatted', 'none');
  expect(await editorText(page)).toBe(storedJson);
  await expect(page.locator('[data-testid="cell-editor-beautify-reset"]')).toBeDisabled();

  // The 'text' row has no lossless formatter: both buttons disabled.
  let textRowIndex = -1;
  for (let row = 0; row < 13; row++) {
    if ((await kindOf(page, row)) === 'text') {
      textRowIndex = row;
      break;
    }
  }
  expect(textRowIndex).toBeGreaterThanOrEqual(0);
  await selectCell(page, textRowIndex, 'sample');
  await expect(page.locator('[data-testid="cell-editor-beautify-indented"]')).toBeDisabled();
  await expect(page.locator('[data-testid="cell-editor-beautify-compact"]')).toBeDisabled();

  // --- scenario 5: lossless numbers --------------------------------------------------------
  await selectCell(page, jsonRow, 'sample');
  await page.click('[data-testid="cell-editor-beautify-indented"]');
  expect(await editorText(page)).toContain('12345678901234567890');
  await page.click('[data-testid="cell-editor-beautify-compact"]');
  expect(await editorText(page)).toContain('12345678901234567890');
  await page.click('[data-testid="cell-editor-beautify-reset"]');

  // --- scenario 6: manual override sticks per column, for the session --------------------
  await selectCell(page, jsonRow, 'sample');
  await selectFormat(page, 'text');
  await expect(panel).toHaveAttribute('data-format', 'text');

  for (const row of [1, 2]) {
    await selectCell(page, row, 'sample');
    await expect(panel).toHaveAttribute('data-format', 'text');
    await expect(panel).toHaveAttribute(
      'data-detected',
      expectedFormatFor(await kindOf(page, row)),
    );
  }

  await openRowMenu(page, FORMATS_PATH);
  await page.click('[data-testid="menu-item-open-data-new-tab"]');
  await expect(
    page.locator('[data-testid="grid-header-cell"][data-column="sample"]'),
  ).toBeVisible();
  const secondTabId = (await page
    .locator('[data-testid="tab"][data-active="true"]')
    .getAttribute('data-tab-id')) as string;
  expect(secondTabId).not.toBe(tabId);

  await selectCell(page, jsonRow, 'sample');
  await expect(panel).toHaveAttribute('data-format', 'text'); // sticks across tabs, same (conn, path, column)

  //   // A different column on the same row keeps its own auto-detection. Asserting format equals detected (not "not text")
  //   // is load-bearing: 'kind' holds the word "json", which auto-detects as 'text', so a leaked override would pass a bare
  //   // `not.toHaveAttribute('data-format', 'text')`.
  await selectCell(page, jsonRow, 'kind');
  const [kindFormat, kindDetected] = await Promise.all([
    panel.getAttribute('data-format'),
    panel.getAttribute('data-detected'),
  ]);
  expect(kindFormat).toBe(kindDetected);

  await selectCell(page, jsonRow, 'sample');
  await selectFormat(page, 'auto');
  await expect(panel).toHaveAttribute('data-format', 'json');

  //   // --- scenario 6b: the format picker validates and explains itself ---
  const invalidChip = page.locator('[data-testid="cell-editor-invalid"]');
  await expect(invalidChip).toHaveCount(0);

  //   // An explicit 'json' override (auto-detection would reclassify broken JSON as text) surfaces a hand-typed syntax error
  //   // as "broken JSON, invalid at offset N".
  await selectFormat(page, 'json');
  await page.locator('[data-testid="cell-editor-panel"] .view-lines').click();
  await page.keyboard.press(SELECT_ALL);
  await page.keyboard.type('{"a":}');
  await expect(invalidChip).toBeVisible();
  await expect(invalidChip).toContainText(/Broken JSON, invalid at offset \d+/);

  await page.click('[data-testid="cell-editor-beautify-reset"]');
  await expect(invalidChip).toHaveCount(0);

  //   // Plain text overridden to iso8601 is the "my timestamp is wrong" case: the stored value is not a parseable timestamp.
  await selectCell(page, textRowIndex, 'sample');
  await selectFormat(page, 'iso8601');
  await expect(panel).toHaveAttribute('data-format', 'iso8601');
  await expect(invalidChip).toBeVisible();
  await expect(invalidChip).toContainText('Not a valid timestamp for this format.');

  //   // Each picker row explains itself on hover from FORMAT_HELP (same source as the trigger tooltip). Hover the row so its
  //   // Tooltip content renders.
  await page.click('[data-testid="cell-editor-format"]');
  await page.locator('[data-testid="menu-item-format-iso8601"]').hover();
  await expect(page.locator('[data-slot="tooltip-content"]').first()).toContainText(
    'ISO 8601 date and time.',
  );
  await page.locator('[data-testid="menu-item-format-json"]').hover();
  await expect(page.locator('[data-slot="tooltip-content"]').first()).toContainText(
    'A JSON document. Objects and arrays get syntax highlighting and can be beautified.',
  );
  //   // The open tooltip popper can overlap the next menu item and intercept its click: move off trigger and content first.
  await page.mouse.move(0, 0);
  await expect(page.locator('[data-slot="tooltip-content"]')).toHaveCount(0);
  await page.click('[data-testid="menu-item-format-auto"]');
  await expect(panel).toHaveAttribute('data-format', 'text');
  await expect(invalidChip).toHaveCount(0);

  // --- scenario 7: NULL, empty, truncated -------------------------------------------------
  const nullsRow = await findRow(page, NULLS_PATH);
  await nullsRow.dblclick();
  await expect(page.locator('[data-testid="grid-header-cell"][data-column="label"]')).toBeVisible();

  await selectCell(page, 0, 'label');
  await expect(page.locator('[data-testid="cell-editor-badge-null"]')).toBeVisible();
  await expect(page.locator('[data-testid="cell-editor-format"]')).toBeDisabled();

  await selectCell(page, 1, 'label');
  await expect(page.locator('[data-testid="cell-editor-badge-empty"]')).toBeVisible();

  await scrollColumnIntoView(page, 'big_text', 3);
  await selectCell(page, 3, 'big_text');
  await expect(page.locator('[data-testid="cell-editor-badge-truncated"]')).toBeVisible();
  await expect(page.locator('[data-testid="cell-editor-status"]')).toContainText('64.0 KB');
  //   // A truncated value is read-only; the sibling test covers both editors refusing it.
  await expect(panel).toHaveAttribute('data-read-only-reason', 'value-truncated');

  //   // Captured here, not at the top: scenarios 1-7 open several tables. The zero-ops invariant below covers only the cell
  //   // editor's own interactions, with no further table opens on this connection.
  const opsBaseline = {
    control: controlOpsFor(control.log(), CONNECTION_ID),
    stream: streamOpsFor(await stream.ops(), CONNECTION_ID),
  };

  //   // --- scenario 8: selection semantics -----------------------------------------------------
  //   // Switch back by tab id, not dblclick: two tabs on (connection, FORMATS_PATH) exist after scenario 6.
  await page.locator(`[data-testid="tab"][data-tab-id="${tabId}"]`).click();
  await expect(
    page.locator('[data-testid="grid-header-cell"][data-column="sample"]'),
  ).toBeVisible();

  await selectCell(page, 0, 'sample');
  await panel.waitFor();
  //   // Any multi-cell range (same-column shift-click included) has no single value to show, like a row/column selection.
  //   // Only a degenerate one-cell range counts as "one cell selected".
  await gridCell(page, 2, 'sample').click({
    modifiers: ['Shift'],
  });
  await expect(page.locator('[data-testid="cell-editor"]')).toBeHidden();

  //   // A row selection has no single cell: the panel auto-hides instead of showing a placeholder.
  await page.locator('[data-testid="grid-gutter-cell"]').first().click();
  await expect(page.locator('[data-testid="cell-editor"]')).toBeHidden();

  await selectCell(page, 0, 'sample');
  await panel.waitFor();
  //   // The column-select trigger is a narrow strip at the header cell's left edge, apart from the sort target (the rest of
  //   // the cell).
  await page
    .locator('[data-testid="grid-header-cell"][data-column="kind"] .header-select-zone')
    .click();
  await expect(page.locator('[data-testid="cell-editor"]')).toBeHidden();

  //   // --- scenario 9: an editable cell is editable; blurring the editor auto-stages into the same pending-change set as the
  //   // grid's inline edit and the toolbar's Commit/Discard. `formats` has a primary key and the connection is writable, so
  //   // the cell has no read-only reason. No Save button: leaving the editor (or Ctrl+Enter) stages.
  await selectCell(page, 0, 'sample');
  await panel.waitFor();
  await expect(panel).not.toHaveAttribute('data-read-only-reason');
  await expect(page.locator('[data-testid="cell-editor-save"]')).toHaveCount(0);

  const beforeType = await editorText(page);
  await page.locator('[data-testid="cell-editor-panel"] .view-lines').click();
  await page.keyboard.press(SELECT_ALL);
  await page.keyboard.type('"edited from the cell editor"');
  expect(await editorText(page)).not.toBe(beforeType);

  // Blur by moving focus to the format select, still inside the panel but outside the editor.
  await page.locator('[data-testid="cell-editor-format"]').focus();
  await expect(gridCell(page, 0, 'sample')).toHaveClass(/pending-edit/);
  expect(await cellText(page, 0, 'sample')).toBe('"edited from the cell editor"');

  //   // Discard first: scenario 10 asserts zero DB operations, and a pending edit must not leak into the read-only scenario.
  await page.click('[data-testid="toolbar-discard-changes"]');
  await expect(gridCell(page, 0, 'sample')).not.toHaveClass(/pending-edit/);

  //   // Clicking Revert straight from the editor moves focus, which fires the auto-stage blur and races the click handler.
  //   // resetBuffer() un-stages via SelectedCell.onRevert regardless, so the pending edit must be gone, not just the text.
  const originalSample = await cellText(page, 0, 'sample');
  await page.locator('[data-testid="cell-editor-panel"] .view-lines').click();
  await page.keyboard.press(SELECT_ALL);
  await page.keyboard.type('"edited then reverted"');
  await page.click('[data-testid="cell-editor-beautify-reset"]');
  expect(await editorText(page)).toBe(originalSample);
  await expect(gridCell(page, 0, 'sample')).not.toHaveClass(/pending-edit/);
  expect(await cellText(page, 0, 'sample')).toBe(originalSample);
  await expect(page.locator('[data-testid="toolbar-commit-changes"]')).toHaveCount(0);

  // Ctrl+Enter stages immediately, without needing to blur.
  await page.locator('[data-testid="cell-editor-panel"] .view-lines').click();
  await page.keyboard.press(SELECT_ALL);
  await page.keyboard.type('"edited via ctrl-enter"');
  await page.keyboard.press(await primaryChord(page, 'Enter'));
  await expect(gridCell(page, 0, 'sample')).toHaveClass(/pending-edit/);
  expect(await cellText(page, 0, 'sample')).toBe('"edited via ctrl-enter"');

  //   // Show changes diffs the buffer against the stored value, also after reselecting a staged cell (base is
  //   // SelectedCell.original).
  const diffToggle = page.locator('[data-testid="cell-editor-diff-toggle"]');
  const diffPane = page.locator('[data-testid="cell-editor-diff"]');
  const expectStagedDiff = async (): Promise<void> => {
    await expect(diffToggle).toBeEnabled();
    await diffToggle.click();
    await expect(diffPane).toBeVisible();
    await expect(page.locator('[data-testid="cell-editor-encoded"]')).toBeHidden();
    const sides = await diffEditorText(diffPane);
    expect(sides.modified.trimEnd()).toBe('"edited via ctrl-enter"');
    expect(JSON.parse(sides.original)).toEqual(JSON.parse(originalSample));
    await diffToggle.click();
    await expect(diffPane).toBeHidden();
    await expect(page.locator('[data-testid="cell-editor-encoded"]')).toBeVisible();
  };
  await expectStagedDiff();
  await selectCell(page, 1, 'sample');
  await selectCell(page, 0, 'sample');
  expect((await editorText(page)).trimEnd()).toBe('"edited via ctrl-enter"');
  await expectStagedDiff();

  await page.click('[data-testid="toolbar-discard-changes"]');
  await expect(diffToggle).toBeDisabled();
  expect(await editorText(page)).toBe(originalSample);

  //   // Collapse connection 1's root first: every descendant row shares the `data-path` values connection 2 renders, and
  //   // findRow()/expandRow() match on `data-path` alone.
  const firstConnRow = connectionRow(page);
  await expect(firstConnRow).toHaveCount(1);
  await firstConnRow.locator('[data-testid="tree-twisty"]').click();

  await fillConnectionDialog(page, { name: 'Cell Editor DB (RO)', color: 'red', readOnly: true });
  const roConnRow = connectionRow(page, 'Cell Editor DB (RO)');
  await expect(roConnRow).toBeVisible();
  await roConnRow.click({ button: 'right' });
  await page.click('[data-testid="menu-item-connect"]');
  await expect(roConnRow.locator('.status-dot')).toHaveAttribute('data-status', 'connected', {
    timeout: 10_000,
  });
  await roConnRow.locator('[data-testid="tree-twisty"]').click();
  await expandRow(page, DB_PATH);
  await expandRow(page, APP_PATH);
  const roFormatsRow = await findRow(page, FORMATS_PATH);
  await roFormatsRow.dblclick();
  await expect(
    page.locator('[data-testid="grid-header-cell"][data-column="sample"]'),
  ).toBeVisible();
  await selectCell(page, 0, 'sample');
  await panel.waitFor();
  await expect(panel).toHaveAttribute('data-read-only-reason', 'connection-read-only');

  // Back to the original (writable) tab for the remaining scenarios.
  await page.locator(`[data-testid="tab"][data-tab-id="${tabId}"]`).click();
  await expect(
    page.locator('[data-testid="grid-header-cell"][data-column="sample"]'),
  ).toBeVisible();

  // --- scenario 10: zero operations ---------------------------------------------------------
  const opsAfter = {
    control: controlOpsFor(control.log(), CONNECTION_ID),
    stream: streamOpsFor(await stream.ops(), CONNECTION_ID),
  };
  expect(opsAfter).toEqual(opsBaseline);

  //   // --- scenario 11: the editor instance is reused across cells, never re-created --------------
  //   // MonacoHost creates its editor once in onMounted, so a re-create means a new `.monaco-editor` subtree and the marker
  //   // below would not survive.
  const monacoRoot = panel.locator('[data-testid="cell-editor-encoded"] .monaco-editor');
  await monacoRoot.evaluate((el) => el.setAttribute('data-kira-p81-instance', 'pinned'));
  await selectCell(page, 3, 'sample');
  await expect
    .poll(async () => (await panel.getAttribute('data-cell-key')) ?? '')
    .toBe(`${tabId}:3:sample`);
  await expect(
    panel.locator(
      '[data-testid="cell-editor-encoded"] .monaco-editor[data-kira-p81-instance="pinned"]',
    ),
  ).toHaveCount(1);
  //   // Reused and repopulated: a bare identity check misses the second half.
  //   // Scoped to the encoded pane: row 3 (base64) opens a second MonacoHost, so the panel-wide `editorText(page)` helper is
  //   // ambiguous.
  expect(await sharedEditorText(panel.locator('[data-testid="cell-editor-encoded"]'))).toBe(
    await cellText(page, 3, 'sample'),
  );

  //   // --- scenario 12: visibility follows selection, no manual toggle ------------
  await page.locator('[data-testid="grid-gutter-cell"]').first().click();
  await expect(page.locator('[data-testid="cell-editor"]')).toBeHidden();
  await selectCell(page, 3, 'sample');
  await expect(page.locator('[data-testid="cell-editor"]')).toBeVisible();
  await expect(panel).toHaveAttribute('data-cell-key', `${tabId}:3:sample`);

  expect(consoleErrors).toEqual([]);
});

const CONNECTION_ID_2 = 'conn-cell-editor-actions';
const CONNECTION_SUMMARY_2 = postgresConnectionSummary(
  CONNECTION_ID_2,
  'Format Actions DB',
  'blue',
);

const CONTROL_2: ControlSnapshot[] = [
  { channel: IPC.connectionsList, response: [] },
  {
    channel: IPC.connectionsCreate,
    args: connectionCreateArgs('Format Actions DB', 'blue'),
    response: CONNECTION_SUMMARY_2,
  },
  ...connectAndExpandControl(CONNECTION_ID_2),
];

const PORT_2: PortSnapshot[] = tableReadsFor(CONNECTION_ID_2, [
  FORMATS_PATH,
  WIDE_PATH,
  NULLS_PATH,
]);

test('cell editor — UUID generate, timestamp translate pane, hex/base64 decoded pane', async ({
  relaunch,
  consoleErrors,
}) => {
  // One long scenario (~30s idle); the 60s default leaves no headroom under CPU contention.
  test.setTimeout(120_000);
  const { window: page } = await relaunch({ control: CONTROL_2, stream: PORT_2 });
  await connectAndExpand(page, { name: 'Format Actions DB', color: 'blue' });

  const formatsRow = await findRow(page, FORMATS_PATH);
  await formatsRow.dblclick();
  await expect(page.locator('[data-testid="data-grid"]')).toBeVisible();
  await expect(
    page.locator('[data-testid="grid-header-cell"][data-column="sample"]'),
  ).toBeVisible();
  const panel = page.locator('[data-testid="cell-editor-panel"]');
  const encoded = page.locator('[data-testid="cell-editor-encoded"]');
  const encodedText = () => sharedEditorText(encoded);

  //   // Fixture row order (0001_seed.sql INSERT order): 3=base64, 4=hex, 5=epochSeconds.
  //   // Row 8's 'uuid' sample detects as plain text.

  //   // --- generators panel: never format-gated ---
  let plainTextRow = -1;
  for (let row = 0; row < 13; row++) {
    if ((await kindOf(page, row)) === 'text') {
      plainTextRow = row;
      break;
    }
  }
  expect(plainTextRow).toBeGreaterThanOrEqual(0);
  await selectCell(page, plainTextRow, 'sample');
  await panel.waitFor();
  await expect(panel).toHaveAttribute('data-detected', 'text');

  //   // The gate is gone: this cell's format is plain text and the trigger is enabled anyway.
  const generateTrigger = page.locator('[data-testid="cell-editor-generate"]');
  await expect(generateTrigger).toBeEnabled();
  const plainTextCell = gridCell(page, plainTextRow, 'sample');

  await generateTrigger.click();
  await page.click('[data-testid="cell-editor-generate-uuid"]');
  expect(await editorText(page)).toMatch(
    /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/i,
  );
  // One-shot, like Ctrl+Enter — stages immediately, with no blur needed first.
  await expect(plainTextCell).toHaveClass(/pending-edit/);
  await page.click('[data-testid="toolbar-discard-changes"]');

  await generateTrigger.click();
  await page.click('[data-testid="cell-editor-generate-ulid"]');
  expect(await editorText(page)).toMatch(/^[0-9A-Z]{26}$/);
  await page.click('[data-testid="toolbar-discard-changes"]');

  await generateTrigger.click();
  await page.click('[data-testid="cell-editor-generate-token"]');
  expect(await editorText(page)).toMatch(/^[0-9a-f]{32}$/);
  await page.click('[data-testid="toolbar-discard-changes"]');

  //   // "Now" is format-aware: effective format 'text' (no override) spells an ISO-8601 timestamp, not an epoch count.
  await generateTrigger.click();
  await page.click('[data-testid="cell-editor-generate-now"]');
  expect(await editorText(page)).toMatch(/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}\.\d{3}Z$/);
  await page.click('[data-testid="toolbar-discard-changes"]');

  //   // Exactly one byte figure: the status badge above carries it, not EditBufferActions.
  await expect(page.locator('[data-testid="cell-editor-byte-badge"]')).toHaveCount(0);
  await expect(page.locator('[data-testid="cell-editor-status"]')).toContainText(
    /\d+( B|\.\d+ (KB|MB))/,
  );

  //   // --- timestamp translate pane ---
  await selectCell(page, 5, 'sample'); // epochSeconds row
  await panel.waitFor();
  await expect(panel).toHaveAttribute('data-detected', 'epochSeconds');
  const tsField = page.locator('[data-testid="cell-editor-timestamp-field"]');
  await expect(tsField).toBeVisible();
  //   // No native system chrome in the panel: the app-owned calendar replaces it.
  await expect(page.locator('input[type="datetime-local"]')).toHaveCount(0);

  //   // Live and bidirectional: typing updates the encoded box on every keystroke, no blur.
  await tsField.fill('2030-06-15 12:30:15');
  await expect.poll(encodedText).toMatch(/^\d+$/);
  const pickedEpoch = Number(await encodedText());
  //   // Round-trips through the reading row (local/UTC): the field and describeTimestamp agree on the moment.
  await expect(page.locator('[data-testid="cell-editor-timestamp-utc"]')).toContainText('2030');
  expect(Math.abs(pickedEpoch - Date.UTC(2030, 5, 15, 12, 30, 15) / 1000)).toBeLessThan(24 * 3600);
  // Nothing staged yet — the field alone doesn't blur the editor.
  await expect(gridCell(page, 5, 'sample')).not.toHaveClass(/pending-edit/);
  await page.locator('[data-testid="cell-editor-format"]').focus();
  await expect(gridCell(page, 5, 'sample')).toHaveClass(/pending-edit/);
  await page.click('[data-testid="toolbar-discard-changes"]');

  // No translate pane for a non-timestamp format.
  await selectCell(page, 0, 'sample');
  await panel.waitFor();
  await expect(page.locator('[data-testid="cell-editor-timestamp-field"]')).toHaveCount(0);

  //   // --- shape preservation: wide_table.ts_a is a Postgres timestamptz defaulted to now(), so its text is in Postgres's
  //   // space+microseconds+offset shape. Editing only the hour must change only the hour digits. -----
  const wideRow2 = await findRow(page, WIDE_PATH);
  await wideRow2.dblclick();
  await scrollColumnIntoView(page, 'ts_a');
  await selectCell(page, 0, 'ts_a');
  await panel.waitFor();
  await expect(panel).toHaveAttribute('data-detected', 'iso8601');
  const originalTs = await encodedText();
  expect(originalTs).toMatch(/^\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2}(\.\d+)?([+-]\d{2}(:\d{2})?|Z)$/);
  const tsFieldValue = await page
    .locator('[data-testid="cell-editor-timestamp-field"]')
    .inputValue();
  const [datePart, timePart] = tsFieldValue.split(' ');
  const [hh, mm, ss] = (timePart ?? '').split(':');
  const bumpedHour = String((Number(hh) + 1) % 24).padStart(2, '0');
  await page
    .locator('[data-testid="cell-editor-timestamp-field"]')
    .fill(`${datePart} ${bumpedHour}:${mm}:${ss}`);
  const afterHourEdit = await encodedText();
  expect(afterHourEdit).not.toBe(originalTs);
  const suffixFrom = (s: string) => s.replace(/^\d{4}-\d{2}-\d{2}[ T]\d{2}/, '');
  expect(suffixFrom(afterHourEdit)).toBe(suffixFrom(originalTs)); // minute/sec/fraction/offset unchanged
  expect(afterHourEdit[10]).toBe(originalTs[10]); // the separator itself (space, not 'T')

  //   // Editing the encoded box back updates the field, again with no blur.
  await encoded.locator('.view-lines').click();
  await page.keyboard.press(SELECT_ALL);
  await page.keyboard.type(originalTs);
  await expect(page.locator('[data-testid="cell-editor-timestamp-field"]')).toHaveValue(
    tsFieldValue,
  );
  await expect(page.locator('[data-testid="cell-editor-timestamp-relative"]')).not.toHaveText('');
  await expect(gridCell(page, 0, 'ts_a')).not.toHaveClass(/pending-edit/); // exploring/typing-then-reverting stages nothing

  //   // --- zone switch preserves the value: Local -> UTC -> Local leaves the encoded buffer byte-identical. ---
  const docBeforeZoneToggle = await encodedText();
  await page.click('[data-testid="cell-editor-timestamp-zone-utc"]');
  await page.click('[data-testid="cell-editor-timestamp-zone-local"]');
  expect(await encodedText()).toBe(docBeforeZoneToggle);

  //   // --- the calendar is app-owned, and exploring it stages nothing ---
  await page.click('[data-testid="cell-editor-timestamp-calendar"]');
  const calendarPopover = page.locator('[data-testid="cell-editor-timestamp-calendar-popover"]');
  //   // The reka Popover content class marks the calendar; toBeVisible() already confirms it renders positioned.
  await expect(calendarPopover).toBeVisible();
  await page.click('[data-testid="datetime-picker-next-month"]');
  await page.keyboard.press('Escape');
  await expect(calendarPopover).toHaveCount(0);
  await expect(gridCell(page, 0, 'ts_a')).not.toHaveClass(/pending-edit/);

  //   // --- month/year jump navigation: the label cycles days -> months -> years; picking a month or year moves only the view,
  //   // never stages. ---
  await page.click('[data-testid="cell-editor-timestamp-calendar"]');
  await expect(calendarPopover).toBeVisible();
  const dtpMode = page.locator('[data-testid="datetime-picker-mode"]');
  const monthLabel = page.locator('[data-testid="datetime-picker-month"]');
  await expect(dtpMode).toHaveAttribute('data-mode', 'days');

  await monthLabel.click(); // days -> months
  await expect(dtpMode).toHaveAttribute('data-mode', 'months');
  await monthLabel.click(); // months -> years
  await expect(dtpMode).toHaveAttribute('data-mode', 'years');

  const yearCell = page.locator('[data-testid="datetime-picker-year-cell"]').first();
  const pickedYear = await yearCell.innerText();
  await yearCell.click(); // picking a year returns to months
  await expect(dtpMode).toHaveAttribute('data-mode', 'months');

  const monthCell = page.locator('[data-testid="datetime-picker-month-cell"]').first();
  const pickedMonth = await monthCell.innerText();
  await monthCell.click(); // picking a month returns to days
  await expect(dtpMode).toHaveAttribute('data-mode', 'days');
  await expect(monthLabel).toContainText(pickedMonth);
  await expect(monthLabel).toContainText(pickedYear);

  // Nothing staged — only the view moved, exactly like the plain prev/next paging above.
  await expect(gridCell(page, 0, 'ts_a')).not.toHaveClass(/pending-edit/);
  await page.keyboard.press('Escape');
  await expect(calendarPopover).toHaveCount(0);

  // Picking a day and blurring stages exactly one pending edit.
  await page.click('[data-testid="cell-editor-timestamp-calendar"]');
  await page
    .locator(
      '[data-testid="datetime-picker-day"][data-in-month="true"]:not([data-selected="true"])',
    )
    .first()
    .click();
  //   // Picking a day does not close the popover (only Escape/click-outside does); close it, or its full-viewport backdrop
  //   // intercepts later clicks.
  await page.keyboard.press('Escape');
  await page.locator('[data-testid="cell-editor-format"]').focus();
  await expect(gridCell(page, 0, 'ts_a')).toHaveClass(/pending-edit/);
  await page.click('[data-testid="toolbar-discard-changes"]');

  // Back to the formats table for the remaining scenarios.
  await formatsRow.dblclick();
  await expect(
    page.locator('[data-testid="grid-header-cell"][data-column="sample"]'),
  ).toBeVisible();

  // --- hex/base64 decoded pane — editing the plaintext re-encodes the raw box, and vice versa ---
  await selectCell(page, 3, 'sample'); // base64 row: "Hello, World!"
  await panel.waitFor();
  await expect(panel).toHaveAttribute('data-detected', 'base64');
  const decoded = page.locator('[data-testid="cell-editor-decoded"]');
  const decodedText = () => sharedEditorText(decoded);
  await expect.poll(decodedText).toContain('Hello, World!');

  await decoded.locator('.view-lines').click();
  await page.keyboard.press(SELECT_ALL);
  await page.keyboard.type('Goodbye!');
  await expect.poll(encodedText).toBe(btoa('Goodbye!'));
  // Blurring stages the re-encoded value, not the plaintext — the grid must show base64.
  await page.locator('[data-testid="cell-editor-format"]').focus();
  await expect(gridCell(page, 3, 'sample')).toHaveClass(/pending-edit/);
  expect(await cellText(page, 3, 'sample')).toBe(btoa('Goodbye!'));
  await page.click('[data-testid="toolbar-discard-changes"]');

  //   // Decoded-pane loop guard: retyping identical plaintext is a no-op write and must not leave the guard armed to swallow
  //   // the next genuine edit.
  await decoded.locator('.view-lines').click();
  await page.keyboard.press(SELECT_ALL);
  await page.keyboard.type('Hello, World!'); // re-encodes to the exact same base64 already there
  await encoded.locator('.view-lines').click();
  await page.keyboard.press(SELECT_ALL);
  await page.keyboard.type(btoa('Second edit'));
  await expect.poll(decodedText).toContain('Second edit');
  await page.locator('[data-testid="cell-editor-format"]').focus();
  await page.click('[data-testid="toolbar-discard-changes"]');

  //   // hex row: bytes 0xcafebabedeadbeef are not valid UTF-8, so the decoded pane shows a note and no second editor.
  await selectCell(page, 4, 'sample');
  await panel.waitFor();
  await expect(panel).toHaveAttribute('data-detected', 'hex');
  await expect(page.locator('[data-testid="cell-editor-decoded"]')).toHaveCount(0);
  await expect(page.locator('[data-testid="cell-editor-decoded-empty"]')).toContainText(
    'aren’t valid text',
  );

  // No decoded pane for a non-binary format.
  await selectCell(page, 0, 'sample');
  await panel.waitFor();
  await expect(page.locator('[data-testid="cell-editor-decoded"]')).toHaveCount(0);
  await expect(page.locator('[data-testid="cell-editor-decoded-empty"]')).toHaveCount(0);

  // --- beautify/reset buttons carry a tooltip once enabled, not just when disabled -------------
  await page.locator('[data-testid="cell-editor-beautify-indented"]').hover();
  await expect(page.locator('[data-slot="tooltip-content"]').first()).toContainText(/./);

  //   // --- modified chip + data-dirty, Escape reverts ---
  await selectCell(page, 0, 'sample'); // json row
  await panel.waitFor();
  await expect(page.locator('[data-testid="cell-editor-modified"]')).toHaveCount(0);
  await expect(panel).toHaveAttribute('data-dirty', 'false');
  const originalJson = await editorText(page);
  await page.locator('[data-testid="cell-editor-panel"] .view-lines').click();
  await page.keyboard.press(SELECT_ALL);
  await page.keyboard.type('"escape me"');
  await expect(page.locator('[data-testid="cell-editor-modified"]')).toBeVisible();
  await expect(panel).toHaveAttribute('data-dirty', 'true');
  //   // Reset's tooltip while enabled, like the beautify pair.
  await page.locator('[data-testid="cell-editor-beautify-reset"]').hover();
  await expect(page.locator('[data-slot="tooltip-content"]').first()).toContainText(/./);
  await page.locator('[data-testid="cell-editor-panel"] .view-lines').press('Escape');
  await expect(page.locator('[data-testid="cell-editor-modified"]')).toHaveCount(0);
  await expect(panel).toHaveAttribute('data-dirty', 'false');
  expect(await editorText(page)).toBe(originalJson);
  await expect(gridCell(page, 0, 'sample')).not.toHaveClass(/pending-edit/);

  //   // --- a truncated value refuses both editors ---
  const nullsRow2 = await findRow(page, NULLS_PATH);
  await nullsRow2.dblclick();
  await scrollColumnIntoView(page, 'big_text', 3);
  await selectCell(page, 3, 'big_text');
  await panel.waitFor();
  await expect(panel).toHaveAttribute('data-read-only-reason', 'value-truncated');
  //   // Monaco has no contenteditable surface: read-only is `readonly` on its hidden `textarea.inputarea`.
  await expect(
    page.locator('[data-testid="cell-editor-encoded"] textarea.inputarea'),
  ).toHaveAttribute('readonly', 'true');
  // The value stays fully readable — only writing it back is refused.
  expect(await sharedEditorText(page.locator('[data-testid="cell-editor-encoded"]'))).not.toBe('');
  await gridCell(page, 3, 'big_text').dblclick();
  await expect(page.locator('[data-testid="grid-cell-input"]')).toHaveCount(0);

  expect(consoleErrors).toEqual([]);
});

const CONNECTION_ID_3 = 'conn-cell-editor-ownership';
const CONNECTION_SUMMARY_3 = postgresConnectionSummary(CONNECTION_ID_3, 'Ownership DB', 'green');

const CONTROL_3: ControlSnapshot[] = [
  { channel: IPC.connectionsList, response: [] },
  {
    channel: IPC.connectionsCreate,
    args: connectionCreateArgs('Ownership DB', 'green'),
    response: CONNECTION_SUMMARY_3,
  },
  ...connectAndExpandControl(CONNECTION_ID_3),
  {
    channel: IPC.treeDefinition,
    args: { connectionId: CONNECTION_ID_3, path: FORMATS_PATH, refresh: false, tabId: null },
    response: {
      definition: { ...FORMATS_DEFINITION_WITHOUT_PATH, path: FORMATS_PATH },
      source: 'server',
    },
  },
];

const PORT_3: PortSnapshot[] = [
  ...tableReadsFor(CONNECTION_ID_3, [FORMATS_PATH]),
  {
    op: DATA_OP.execute,
    payload: { connectionId: CONNECTION_ID_3, path: FORMATS_PATH, statements: ['select 1 as x'] },
    response: {
      kind: 'execute',
      pages: [
        {
          kind: 'tabular',
          columns: SELECT_1_AS_X_COLUMNS,
          rows: SELECT_1_AS_X_ROWS,
          position: {
            offset: 0,
            pageSize: 1,
            hasMore: false,
            nextToken: null,
            prevToken: null,
            strategy: 'offset',
          },
          truncatedCells: 0,
        },
      ],
    },
  },
];

test('cell editor — timestamp controls stay in view at small dock height', async ({ relaunch }) => {
  test.setTimeout(120_000);
  const { window: page } = await relaunch({ control: CONTROL_2, stream: PORT_2 });
  await connectAndExpand(page, { name: 'Format Actions DB', color: 'blue' });
  await (await findRow(page, FORMATS_PATH)).dblclick();
  await expect(page.locator('[data-testid="data-grid"]')).toBeVisible();

  const dock = page.locator('[data-testid="cell-editor"]');
  const controls = ['field', 'calendar', 'zone'].map((id) =>
    page.locator(`[data-testid="cell-editor-timestamp-${id}"]`),
  );
  const height = async (testId: string) =>
    (await page.locator(`[data-testid="${testId}"]`).boundingBox())?.height ?? Number.NaN;
  const expectControlsInside = async () => {
    const dockBox = await dock.boundingBox();
    expect(dockBox).not.toBeNull();
    for (const control of controls) {
      await expect(control).toBeInViewport();
      const box = await control.boundingBox();
      expect(box).not.toBeNull();
      expect((box?.y ?? 0) + (box?.height ?? 0)).toBeLessThanOrEqual(
        (dockBox?.y ?? 0) + (dockBox?.height ?? 0) + 0.5,
      );
    }
  };

  await selectCell(page, 5, 'sample'); // epochSeconds row
  await expect(controls[0]).toBeVisible();
  await expectControlsInside();
  const paneHeight = await height('cell-editor-timestamp-pane');
  const encodedHeight = await height('cell-editor-encoded');

  // Find bar sits above the pane; 34 + 34 + 20 + 72 fits the default dock, not the 120 minimum.
  await page.click('[data-testid="cell-editor-search-toggle"]');
  await expect(page.locator('[data-testid="http-find-input"]')).toBeVisible();
  await expectControlsInside();
  await page.keyboard.press('Escape');
  await expect(page.locator('[data-testid="http-find-bar"]')).toHaveCount(0);

  await page.locator('.cell-splitter').focus();
  await page.keyboard.press('Home');
  await expect
    .poll(async () => (await dock.boundingBox())?.height ?? Number.NaN)
    .toBeCloseTo(120, 0);
  await expectControlsInside();
  expect(Math.abs((await height('cell-editor-timestamp-pane')) - paneHeight)).toBeLessThanOrEqual(
    1,
  );
  expect(await height('cell-editor-encoded')).toBeLessThan(encodedHeight);

  const insideDock = async (testId: string) => {
    const dockBox = await dock.boundingBox();
    const box = await page.locator(`[data-testid="${testId}"]`).boundingBox();
    expect(box?.height ?? -1).toBeGreaterThanOrEqual(0);
    expect((box?.y ?? 0) + (box?.height ?? 0)).toBeLessThanOrEqual(
      (dockBox?.y ?? 0) + (dockBox?.height ?? 0) + 0.5,
    );
  };
  await selectCell(page, 3, 'sample'); // base64 row
  await expect(page.locator('[data-testid="cell-editor-decoded"]')).toBeVisible();
  await insideDock('cell-editor-decoded');
  await selectCell(page, 4, 'sample'); // undecodable row
  await expect(page.locator('[data-testid="cell-editor-decoded-empty"]')).toBeVisible();
  await insideDock('cell-editor-decoded-empty');
});

// // Contract layout-cell-editor. Backend half: appflow TestLayoutCellEditorHeight. The stored dock height is what the dock
// // opens at; a drag writes the new height back inside 120..480.
test('contract: the dock opens at the stored height and a drag persists the new one', async ({
  relaunch,
}) => {
  const layout = contract<{ panel: { cellEditor: { height: number } } }>(
    'layout-cell-editor',
    'LayoutService.GetAll#cellEditor',
  );
  const stored = layout.panel.cellEditor.height;
  const { window: page, control } = await relaunch({
    control: [...CONTROL_2, { channel: IPC.layoutGetAll, response: layout }],
    stream: PORT_2,
  });
  await connectAndExpand(page, { name: 'Format Actions DB', color: 'blue' });
  await (await findRow(page, FORMATS_PATH)).dblclick();
  await expect(page.locator('[data-testid="data-grid"]')).toBeVisible();
  await selectCell(page, 5, 'sample');

  const dock = page.locator('[data-testid="cell-editor"]');
  const dockHeight = async () => (await dock.boundingBox())?.height ?? Number.NaN;
  await expect.poll(dockHeight).toBeCloseTo(stored, 0);

  const handle = await page.locator('.cell-splitter').boundingBox();
  if (!handle) throw new Error('no resize handle');
  const x = handle.x + handle.width / 2;
  const y = handle.y + handle.height / 2;
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x, y - 40, { steps: 5 });
  await page.mouse.up();
  await expect.poll(dockHeight).toBeCloseTo(stored + 40, 0);

  const written = () =>
    control
      .log()
      .filter((e) => e.channel === IPC.layoutSet)
      .map((e) => (e.args as { patch: { panel?: { cellEditor?: { height?: number } } } }).patch)
      .flatMap((p) =>
        p.panel?.cellEditor?.height === undefined ? [] : [p.panel.cellEditor.height],
      );
  await expect.poll(() => written().at(-1)).toBeGreaterThan(stored);
  for (const height of written()) {
    expect(height).toBeGreaterThanOrEqual(120);
    expect(height).toBeLessThanOrEqual(480);
  }
});

test("cell editor — owned by the view, never shows another tab's cell", async ({
  relaunch,
  consoleErrors,
}) => {
  const { window: page } = await relaunch({ control: CONTROL_3, stream: PORT_3 });
  await connectAndExpand(page, { name: 'Ownership DB', color: 'green' });

  const panel = page.locator('[data-testid="cell-editor-panel"]');

  // (1) Open a data tab and select a cell.
  const formatsRow = await findRow(page, FORMATS_PATH);
  await formatsRow.dblclick();
  await expect(page.locator('[data-testid="data-grid"]')).toBeVisible();
  await selectCell(page, 0, 'sample');
  await panel.waitFor();
  const dataTabId = (await panel.getAttribute('data-cell-key'))?.split(':')[0] ?? '';
  await expect(panel).toHaveAttribute('data-cell-key', `${dataTabId}:0:sample`);

  //   // A manual format override, so step (7) can assert it survives the moves ahead (keyed by connection, path, column, not tab).
  await selectFormat(page, 'text');
  await expect(panel).toHaveAttribute('data-format', 'text');

  //   // (2) Ownership: the panel lives inside the tab's own view subtree, not beside it (fails against a shell-mounted singleton).
  const dock = page.locator('[data-testid="main-view"] [data-testid="cell-editor"]');
  await expect(dock).toHaveCount(1);
  await expect(dock).toHaveAttribute('data-tab-id', dataTabId);

  //   // (3) Open a console tab on the same connection, run a query, click a result cell: ConsoleResultGrid publishes but
  //   // neither republishes on mount nor clears on unmount.
  await openRowMenu(page, FORMATS_PATH);
  await page.click('[data-testid="menu-item-open-console"]');
  const consoleTabId =
    (await page
      .locator('[data-testid="tab"][data-tab-kind="console"]')
      .last()
      .getAttribute('data-tab-id')) ?? '';
  await page.locator('[data-testid="console-view"] .view-lines').click();
  await page.keyboard.type('select 1 as x;');
  await page.click('[data-testid="console-run-statement"]');
  await expect(page.locator('[data-testid="console-result-grid"]')).toBeVisible();
  await page.locator('[data-testid="console-result-cell"]').first().click();
  await expect(panel).toHaveAttribute('data-cell-key', new RegExp(`^${consoleTabId}:`));

  //   // (3b) The console dock is a viewer: no reason chip (no write on offer to refuse) and no edit-buffer affordances.
  await expect(panel).toHaveAttribute('data-read-only', 'true');
  await expect(panel).not.toHaveAttribute('data-read-only-reason');
  await expect(panel.locator('[data-testid="cell-editor-generate"]')).toHaveCount(0);
  await expect(panel.locator('[data-testid="cell-editor-modified"]')).toHaveCount(0);
  await expect(panel.locator('[data-testid="cell-editor-byte-badge"]')).toHaveCount(0);
  await expect(panel.locator('[data-testid="cell-editor-beautify-indented"]')).toHaveCount(0);
  await expect(panel.locator('[data-testid="cell-editor-beautify-compact"]')).toHaveCount(0);
  await expect(panel.locator('[data-testid="cell-editor-beautify-reset"]')).toHaveCount(0);
  // Facts about the value, not ways to write it, still show.
  await expect(panel.locator('[data-testid="cell-editor-format"]')).toBeVisible();
  await expect(panel.locator('[data-testid="cell-editor-status"]')).toBeVisible();
  await expect(panel.locator('[data-testid="cell-editor-close"]')).toBeVisible();

  //   // (4) Switch back to the data tab: the panel shows the data tab's cell, never the console tab's.
  await page.locator(`[data-testid="tab"][data-tab-id="${dataTabId}"]`).click();
  await expect(panel).toHaveAttribute('data-cell-key', `${dataTabId}:0:sample`);
  const dockHeight = await dock.evaluate((el) => el.getBoundingClientRect().height);

  //   // (5) Switch to the console tab again: its own cell is back unchanged (a backgrounded tab keeps its selection).
  await page.locator(`[data-testid="tab"][data-tab-id="${consoleTabId}"]`).click();
  await expect(panel).toHaveAttribute('data-cell-key', new RegExp(`^${consoleTabId}:`));
  //   // The panel height is a persisted global, not per-tab: it must not visually reset.
  //   // reka's SplitterPanel (size-unit="px") converts the stored px to a percentage of each view's SplitterGroup height, so
  //   // a sub-pixel gap between views of slightly different heights is expected; a real reset jumps by far more than 1px.
  const consoleDockHeight = await dock.evaluate((el) => el.getBoundingClientRect().height);
  expect(Math.abs(consoleDockHeight - dockHeight)).toBeLessThan(1);

  //   // (6) A definition tab mounts no dock: switching from a cell-bearing tab into it must not keep the old cell.
  await openRowMenu(page, FORMATS_PATH);
  await page.click('[data-testid="menu-item-open-definition"]');
  await expect(page.locator('[data-testid="definition-view"]')).toBeVisible();
  await expect(page.locator('[data-testid="cell-editor"]')).toHaveCount(0);

  //   // (7) Switch back to the data tab: the panel returns and the format override from step (1) still applies.
  await page.locator(`[data-testid="tab"][data-tab-id="${dataTabId}"]`).click();
  await expect(panel).toHaveAttribute('data-cell-key', `${dataTabId}:0:sample`);
  await expect(panel).toHaveAttribute('data-format', 'text');

  //   // (8) Closing the tab frees its record: no stale panel, no console error. Close the console and definition tabs first:
  //   // closeTab() reactivates the tab at the closed tab's old index, which would be the console tab (it has its own selected
  //   // cell and a dock), a different property than this step checks. Only the data tab stays, so closing it leaves no dock.
  await page
    .locator('[data-testid="tab"][data-tab-kind="definition"] [data-testid="tab-close"]')
    .click();
  await page
    .locator(`[data-testid="tab"][data-tab-id="${consoleTabId}"] [data-testid="tab-close"]`)
    .click();
  await page
    .locator(`[data-testid="tab"][data-tab-id="${dataTabId}"] [data-testid="tab-close"]`)
    .click();
  await expect(page.locator('[data-testid="cell-editor"]')).toHaveCount(0);

  expect(consoleErrors).toEqual([]);
});
