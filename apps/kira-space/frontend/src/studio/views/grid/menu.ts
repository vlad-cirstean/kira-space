import type { MaskKind, MaskRule } from '@shared/domain/mask';
import type { ForeignKeyMeta, ObjectMeta } from '@shared/domain/tree';
import { decodePath } from '@shared/domain/tree';
import { type MessageKey, t } from '@theme/i18n';
import { copyAndAnnounce } from '@workbench/behaviour/clipboard';
import { matchesQuery } from '@workbench/behaviour/match';
import type { MenuItem, MenuRadioOption } from '@workbench/state/contextMenu';
import { useTabsStore } from '../../../state/tabs';
import { defaultCorrelateFor, MASK_KIND_OPTIONS } from '../../project/connection/maskKinds';
import { maskRulesFor, removeMaskRule, upsertMaskRule } from '../../state/maskRules';
import type { RowSnapshot } from '../shared/clipboardFormats';
import type { Selection } from '../shared/slick/selection';
import { type CopyFormat, rowsCopiedMessage, rowsText } from '../shared/slick/selectionCopy';
import { identNeedsQuoting, quoteIdent, quoteLiteral, type SqlDialect } from '../shared/sqlIdent';
import { requestCellFocus } from './focusRequest';
import { usePendingChangesStore } from './pendingChanges';
import { useGridViewStore } from './state';

/** Column names matching any whitespace/comma-separated term of `query`; all names when blank. */
export function filterColumnNames(names: readonly string[], query: string): string[] {
  const terms = query
    .toLowerCase()
    .split(/[\s,]+/)
    .filter((term) => term !== '');
  if (terms.length === 0) return [...names];
  return names.filter((name) => terms.some((term) => matchesQuery(name, term)));
}

// Pure half of ColumnsMenu.vue's `close()`: "None" seeds `selected` from the primary-key columns, empty for
// any PK-less relation (every Postgres/MySQL view or matview, PK-less tables). Zero selected falls back to
// null ("all columns") rather than a projection selecting nothing, as `nextProjectionAfterHidingColumn`.
export function nextProjectionFromSelectedColumns(
  selectedColumnNames: readonly string[],
  allColumnNames: readonly string[],
): string[] | null {
  if (selectedColumnNames.length === 0 || selectedColumnNames.length === allColumnNames.length) {
    return null;
  }
  return [...selectedColumnNames];
}

// Pure half of "Hide column", split out so hiding the last column is testable without `setProjection`'s
// `load()` pipeline. Returns null ("all columns") rather than [] when nothing is left: every SQL adapter
// turns a non-nil empty projection into `SELECT  FROM ...`, a syntax error that persists in
// tabs.state_json across reloads.
export function nextProjectionAfterHidingColumn(
  currentProjection: string[] | null,
  allColumnNames: string[],
  columnName: string,
): string[] | null {
  const current = currentProjection ?? allColumnNames;
  const next = current.filter((c) => c !== columnName);
  return next.length === 0 ? null : next;
}

// Produced locally from the path, never round-tripped to the engine for a string join (as
// `qualifiedName()` in SlickGridHost.vue and `qualifiedNameFor` in project/menus.ts). Exported for the preview popover header.
const QUALIFIED_KINDS = new Set(['schema', 'table', 'view', 'matview']);
export function qualifiedNameForPath(connectionId: string, path: string): string {
  return decodePath(connectionId, path)
    .segments.filter((s) => QUALIFIED_KINDS.has(s.kind))
    .map((s) => s.name)
    .join('.');
}

const PLAIN_NUMBER_RE = /^-?(?:0|[1-9]\d*)(?:\.\d+)?$/;

export interface FkNavContext {
  connectionId: string;
  dialect: SqlDialect | undefined;
  rowValues: Record<string, string | null>;
  /** Source-row columns the page types as numbers: their values go bare into the filter. */
  numericColumns: ReadonlySet<string>;
}

// Builds "<refCol> = <val> AND ..." for a (possibly composite) FK edge against the target table's columns,
// sourcing values from this row via the edge's columns. Shared by `meta.foreignKeys` and `meta.referencedBy`
// (same "my columns, their referencedPath/referencedColumns" convention). Returns null, never IS NULL,
// when a source value is missing or NULL: there is no row to jump to, unlike filter-by-value, which treats
// NULL as a real predicate. Exported: the preview popover scopes its tab-free `data.read` with it.
export function foreignKeyValueFilter(
  dialect: SqlDialect | undefined,
  columns: string[],
  referencedColumns: string[],
  rowValues: Record<string, string | null>,
  numericColumns: ReadonlySet<string>,
): string | null {
  const parts: string[] = [];
  for (let i = 0; i < columns.length; i++) {
    const source = columns[i] as string;
    const value = rowValues[source];
    if (value === undefined || value === null) return null;
    const ref = referencedColumns[i] as string;
    const column = identNeedsQuoting(dialect, ref) ? quoteIdent(dialect, ref) : ref;
    const bare = numericColumns.has(source) && PLAIN_NUMBER_RE.test(value);
    parts.push(`${column} = ${bare ? value : quoteLiteral(dialect, value)}`);
  }
  return parts.join(' AND ');
}

// Always a new tab, pre-filtered to this row's value(s) on the target. No-op if `foreignKeyValueFilter` builds no clause.
function navigateForeignKey(entry: ForeignKeyMeta, ctx: FkNavContext): void {
  const filter = foreignKeyValueFilter(
    ctx.dialect,
    entry.columns,
    entry.referencedColumns,
    ctx.rowValues,
    ctx.numericColumns,
  );
  if (filter === null) return;
  const opened = useTabsStore().openDataTab(ctx.connectionId, entry.referencedPath, {
    newTab: true,
  });
  if (!opened) return;
  const tabId = opened.id;
  void useGridViewStore().setFilter(tabId, filter);
}

/** The jump `navigateForeignKey` performs, then a request to land the caret in the related record: the
 *  grid tab is the edit surface, so "edit the related record" opens it there and selects a cell.
 *
 *  `newTab: true`: reusing a tab on the same target is unsafe, since a filter change would re-scope its
 *  page. `await setFilter` before requesting focus: it resolves after `load()` calls `setPage`, so the
 *  store holds the filtered page; requesting earlier risks the target tab's first unfiltered mount-load
 *  consuming the request and selecting the wrong record. */
async function editReferencedRow(entry: ForeignKeyMeta, ctx: FkNavContext): Promise<void> {
  const filter = foreignKeyValueFilter(
    ctx.dialect,
    entry.columns,
    entry.referencedColumns,
    ctx.rowValues,
    ctx.numericColumns,
  );
  if (filter === null) return;
  const opened = useTabsStore().openDataTab(ctx.connectionId, entry.referencedPath, {
    newTab: true,
  });
  if (!opened) return;
  const tabId = opened.id;
  await useGridViewStore().setFilter(tabId, filter);
  requestCellFocus(tabId, { row: 0, prefer: 'first-non-key', edit: true });
}

// Ids derive from the constraint name (unique per table, stable across reloads), matching the file's `saved-filter-${id}`/`menu-item-${col}` convention.
function fkNavItem(idPrefix: string, entry: ForeignKeyMeta, ctx: FkNavContext): MenuItem {
  const label = qualifiedNameForPath(ctx.connectionId, entry.referencedPath);
  return {
    type: 'item',
    id: `${idPrefix}-${entry.name}`,
    label:
      idPrefix === 'go-to-referenced'
        ? t('studio.grid.menu.goToReferenced.label', { table: label })
        : `${label}.${entry.referencedColumns.join(', ')}`,
    icon: idPrefix === 'go-to-referenced' ? 'arrow-right' : 'references',
    disabled:
      foreignKeyValueFilter(
        ctx.dialect,
        entry.columns,
        entry.referencedColumns,
        ctx.rowValues,
        ctx.numericColumns,
      ) === null,
    run: () => navigateForeignKey(entry, ctx),
  };
}

// One item per outbound FK whose columns include this cell's column. Shared by `cellMenu()` and the grid
// cell's nav button (DataGrid.vue) so they never disagree about what is navigable.
export function foreignKeyNavItems(
  columnName: string,
  meta: ObjectMeta | null,
  ctx: FkNavContext,
): MenuItem[] {
  if (!meta) return [];
  return meta.foreignKeys
    .filter((fk) => fk.columns.includes(columnName))
    .map((fk) => fkNavItem('go-to-referenced', fk, ctx));
}

// Mirrors `fkNavItem` one for one (same disabled predicate, same id convention). The only edit entry point for a referenced row.
function fkEditItem(entry: ForeignKeyMeta, ctx: FkNavContext): MenuItem {
  const label = qualifiedNameForPath(ctx.connectionId, entry.referencedPath);
  return {
    type: 'item',
    id: `edit-referenced-${entry.name}`,
    label: t('studio.grid.menu.editReferenced.label', { table: label }),
    icon: 'edit',
    disabled:
      foreignKeyValueFilter(
        ctx.dialect,
        entry.columns,
        entry.referencedColumns,
        ctx.rowValues,
        ctx.numericColumns,
      ) === null,
    run: () => void editReferencedRow(entry, ctx),
  };
}

// Mirrors `foreignKeyNavItems` one for one, spliced into `cellMenu`'s `fkItems` right after the nav items.
function foreignKeyEditItems(
  columnName: string,
  meta: ObjectMeta | null,
  ctx: FkNavContext,
): MenuItem[] {
  if (!meta) return [];
  return meta.foreignKeys
    .filter((fk) => fk.columns.includes(columnName))
    .map((fk) => fkEditItem(fk, ctx));
}

// Flat "<qualified referencing table>.<col(s)>" items, one per meta.referencedBy entry — shown
// only when columnName is part of the table's primary key. Flat (no submenu wrapper) so the cell
// button's own popup can use it directly; referencedByMenuItems below wraps it for the right-click
// menu.
export function referencedByItems(
  columnName: string,
  meta: ObjectMeta | null,
  ctx: FkNavContext,
): MenuItem[] {
  if (!meta?.primaryKey?.includes(columnName) || meta.referencedBy.length === 0) return [];
  return meta.referencedBy.map((fk) => fkNavItem('referenced-by', fk, ctx));
}

// `referencedByItems` in a "Referenced by" submenu; [] (not a lone separator) when empty, so `cellMenu()` can splice it unconditionally.
function referencedByMenuItems(
  columnName: string,
  meta: ObjectMeta | null,
  ctx: FkNavContext,
): MenuItem[] {
  const items = referencedByItems(columnName, meta, ctx);
  if (items.length === 0) return [];
  return [
    {
      type: 'submenu',
      id: 'referenced-by',
      label: t('studio.definition.constraint.type.referencedBy.label'),
      icon: 'references',
      items,
    },
  ];
}

export interface CellMenuContext {
  tabId: string;
  row: number;
  columnName: string;
  /** Display text (the masking-aware wrapper's value; copy follows display). Used only by Copy with
   *  header; never for the filter or FK literals (see `rowValues`). */
  isNull: boolean;
  text: string;
  /** What this cell copies as `format`: the same text the keyboard copy writes. */
  copy: (format: CopyFormat) => string;
  dialect: SqlDialect | undefined;
  canEdit: boolean;
  /** Separate from canEdit: an engine can offer update without delete, or vice versa. */
  canDelete: boolean;
  isDeleted: boolean;
  /** The server computes a generated column's value: Edit/Set NULL must refuse it as `onBeforeEditCell` does, not just insert paths. */
  isGenerated: boolean;
  /** This cell's raw value is truncated (the engine's 64 KiB cap): "Filter by this value" would match only
   *  the stored prefix, i.e. nothing real. A staged, uncommitted edit is not treated so: `rowValues`
   *  comes from `displayCell`'s staged-over-real merge, so a staged value is exactly what would commit,
   *  unmasked and precise. Filtering by it is a well-defined `IS NULL`/`= <literal>` query, and matching 0
   *  committed rows is the correct answer. */
  truncated: boolean;
  startEdit: () => void;
  /** DataGrid.vue's `onPaste`, a guarded handler this menu had no row for. */
  onPaste: () => void;
  meta: ObjectMeta | null;
  connectionId: string;
  /** Raw page values (`cell()`), never the masking-aware display wrapper: a masked or truncated display
   *  value as a filter or FK-join literal would match nothing or describe the wrong row. */
  rowValues: Record<string, string | null>;
  numericColumns: ReadonlySet<string>;
}

// Copy / Copy with header / Copy as JSON / Paste / Edit / Set NULL / Filter by this value / Go to referenced row / Referenced by.
export function cellMenu(ctx: CellMenuContext): MenuItem[] {
  const editDisabled = !ctx.canEdit || ctx.isDeleted || ctx.isGenerated;
  // Built from raw `rowValues`, never `ctx.text`/`ctx.isNull` (the masked/display pair): a masked or
  // truncated cell under preview compared against text nothing in the table matches.
  const rawValue = ctx.rowValues[ctx.columnName] ?? null;
  const filterExpr =
    rawValue === null
      ? `${quoteIdent(ctx.dialect, ctx.columnName)} IS NULL`
      : `${quoteIdent(ctx.dialect, ctx.columnName)} = ${quoteLiteral(ctx.dialect, rawValue)}`;
  // A truncated cell has no reliable raw value to filter on; refuse rather than match only the stored
  // prefix. A staged cell is not included (see the `truncated` field doc).
  const filterDisabled = ctx.truncated;
  const fkCtx: FkNavContext = {
    connectionId: ctx.connectionId,
    dialect: ctx.dialect,
    rowValues: ctx.rowValues,
    numericColumns: ctx.numericColumns,
  };
  // Always-present array; empty sub-arrays disappear, like `rowMenu()`'s copy-rows submenu.
  const fkItems = [
    ...foreignKeyNavItems(ctx.columnName, ctx.meta, fkCtx),
    ...foreignKeyEditItems(ctx.columnName, ctx.meta, fkCtx),
    ...referencedByMenuItems(ctx.columnName, ctx.meta, fkCtx),
  ];

  return [
    {
      type: 'item',
      id: 'copy',
      label: t('common.action.copy.label'),
      icon: 'copy',
      // Display-only: DataGrid.vue's `onKeydown` binds Cmd/Ctrl+C but branches on selection kind in a way
      // one menu row cannot express, so this is tagged for its printed key and not dispatched here.
      shortcut: 'grid.copy',
      run: () =>
        void copyAndAnnounce(
          ctx.copy('tsv'),
          ctx.truncated
            ? t('studio.copy.truncated.announce', { count: 1 })
            : t('studio.copy.cell.announce'),
        ),
    },
    {
      type: 'item',
      id: 'copy-with-header',
      label: t('studio.copy.withHeader.label'),
      icon: 'copy',
      run: () =>
        void copyAndAnnounce(
          `${ctx.columnName}\n${ctx.isNull ? '' : ctx.text}`,
          t('studio.copy.withHeader.announce'),
        ),
    },
    {
      type: 'item',
      id: 'copy-as-json',
      label: t('common.action.copyAsJson.label'),
      icon: 'copy',
      run: () =>
        void copyAndAnnounce(
          ctx.copy('json'),
          ctx.truncated
            ? t('studio.copy.truncated.announce', { count: 1 })
            : t('common.copy.copiedJson.announce'),
        ),
    },
    {
      type: 'item',
      id: 'paste',
      label: t('common.action.paste.label'),
      icon: 'clippy',
      disabled: !ctx.canEdit,
      shortcut: 'grid.paste',
      run: () => ctx.onPaste(),
    },
    { type: 'separator' },
    {
      type: 'item',
      id: 'edit',
      label: t('common.action.edit.label'),
      icon: 'edit',
      disabled: editDisabled,
      shortcut: 'grid.edit',
      run: () => ctx.startEdit(),
    },
    {
      type: 'item',
      id: 'set-null',
      label: t('studio.grid.menu.setNull.label'),
      disabled: editDisabled,
      run: () => usePendingChangesStore().stageNull(ctx.tabId, ctx.row, ctx.columnName),
    },
    {
      // Singular "row": a cell selection is one row, so `rowMenu`'s "row(s)" would mislead. Same
      // shortcut/danger/disabled as `rowMenu`'s Delete so the printed key and keyboard handler cannot drift.
      type: 'item',
      id: 'delete-row',
      label: t('studio.grid.deleteRows.label', { count: 1 }),
      icon: 'trash',
      danger: true,
      disabled: !ctx.canDelete,
      shortcut: 'grid.deleteRows',
      run: () => usePendingChangesStore().stageDelete(ctx.tabId, [ctx.row]),
    },
    {
      type: 'item',
      id: 'filter-by-value',
      label: t('studio.grid.menu.filterByValue.label'),
      icon: 'filter',
      disabled: filterDisabled,
      // Replaces the current filter: a deliberate narrowing, not an accumulating AND-chain.
      run: () => void useGridViewStore().setFilter(ctx.tabId, filterExpr),
    },
    ...(fkItems.length ? [{ type: 'separator' } as const, ...fkItems] : []),
  ];
}

export interface RowMenuContext {
  tabId: string;
  rows: number[]; // the acted-on selection — the clicked row alone if it wasn't already selected (D3)
  qualifiedName: string;
  snapshot: (row: number) => RowSnapshot;
  canEdit: boolean;
  /** Separate from canEdit: an engine can offer update without delete, or vice versa. */
  canDelete: boolean;
  // The dialect quotes identifiers and literals for Copy row(s) > INSERT; undefined with no SQL surface (that item never runs).
  dialect: SqlDialect | undefined;
  /** Kind of the selection this menu acts on. ⌘C is printed on Copy rows ▸ TSV only for `'row'`,
   *  the one kind where ⌘C copies whole rows. */
  selectionKind?: Selection['kind'];
}

// Memoized per `rowMenu()` call so the four Copy row(s) items share one pass over `ctx.rows`; building
// the menu must not pay for a decode only one of them may ask for.
function snapshotsThunk(ctx: RowMenuContext): () => RowSnapshot[] {
  let cached: RowSnapshot[] | null = null;
  return () => (cached ??= ctx.rows.map(ctx.snapshot));
}

function copiedMessage(rows: readonly RowSnapshot[], plainKey: MessageKey): string {
  return rowsCopiedMessage(rows, t(plainKey), (count) =>
    t('studio.copy.truncated.announce', { count }),
  );
}

function hasPendingChange(ctx: RowMenuContext): boolean {
  const store = usePendingChangesStore();
  if (store.isCommitting(ctx.tabId)) return false;
  return ctx.rows.some((row) => store.hasRowChange(ctx.tabId, row));
}

// Copy row(s) > TSV/CSV/JSON/INSERT, Duplicate row(s), Revert row(s), Delete row(s); all act on the full row selection.
export function rowMenu(ctx: RowMenuContext): MenuItem[] {
  // Do not eagerly decode every selected row (`ctx.rows.map(ctx.snapshot)`) when building the menu: it
  // would run on every Delete keypress, which uses this builder only to dispatch ("printed shortcut and
  // executed action cannot drift") and never reads snapshots. Like `headerMenu`'s `columnValues`, a
  // thunk invoked inside `run()`, memoized so the four Copy items share one pass.
  const snapshots = snapshotsThunk(ctx);
  return [
    {
      type: 'submenu',
      id: 'copy-rows',
      label: t('studio.copy.rows.label'),
      icon: 'copy',
      items: [
        {
          type: 'item',
          id: 'copy-rows-tsv',
          label: t('studio.copy.format.tsv.label'),
          // Display-only: Cmd+C on a row selection writes this exact text.
          shortcut: ctx.selectionKind === 'row' ? 'grid.copy' : undefined,
          run: () =>
            void copyAndAnnounce(
              rowsText(snapshots(), 'tsv'),
              copiedMessage(snapshots(), 'studio.copy.tsv.announce'),
            ),
        },
        {
          type: 'item',
          id: 'copy-rows-csv',
          label: t('studio.copy.format.csv.label'),
          run: () =>
            void copyAndAnnounce(
              rowsText(snapshots(), 'csv'),
              copiedMessage(snapshots(), 'studio.copy.csv.announce'),
            ),
        },
        {
          type: 'item',
          id: 'copy-rows-json',
          label: t('common.copyFormat.json.label'),
          run: () =>
            void copyAndAnnounce(
              rowsText(snapshots(), 'json'),
              copiedMessage(snapshots(), 'common.copy.copiedJson.announce'),
            ),
        },
        {
          type: 'item',
          id: 'copy-rows-insert',
          label: t('studio.copy.insert.label'),
          run: () =>
            void copyAndAnnounce(
              rowsText(snapshots(), 'insert', {
                qualifiedName: ctx.qualifiedName,
                dialect: ctx.dialect,
              }),
              copiedMessage(snapshots(), 'studio.copy.insert.announce'),
            ),
        },
      ],
    },
    {
      type: 'item',
      id: 'duplicate-row',
      label: t('studio.grid.menu.duplicateRows.label', { count: ctx.rows.length }),
      icon: 'copy',
      disabled: !ctx.canEdit,
      shortcut: 'grid.duplicateRows',
      run: () => {
        const pendingChangesStore = usePendingChangesStore();
        for (const row of ctx.rows) pendingChangesStore.duplicateAsInsert(ctx.tabId, row);
      },
    },
    {
      type: 'item',
      id: 'revert-row',
      label: t('studio.grid.menu.revertRows.label', { count: ctx.rows.length }),
      icon: 'discard',
      // Only offered when at least one row in the selection actually has something staged
      // (an edit and/or a pending delete) — otherwise "Revert" would be a no-op every time.
      disabled: !hasPendingChange(ctx),
      run: () => {
        const pendingChangesStore = usePendingChangesStore();
        for (const row of ctx.rows) pendingChangesStore.discardRowChange(ctx.tabId, row);
      },
    },
    {
      type: 'item',
      id: 'delete-row',
      label: t('studio.grid.deleteRows.label', { count: ctx.rows.length }),
      icon: 'trash',
      danger: true,
      disabled: !ctx.canDelete,
      shortcut: 'grid.deleteRows',
      run: () => usePendingChangesStore().stageDelete(ctx.tabId, ctx.rows),
    },
  ];
}

export interface HeaderMenuContext {
  tabId: string;
  columnName: string;
  currentSort: 'asc' | 'desc' | null;
  currentProjection: string[] | null;
  allColumnNames: string[];
  columnValues: () => string[]; // the loaded page's values only (§8.5's own scope boundary)
  // The "Mark column as sensitive" submenu's connection: rules are per connection, not per table.
  connectionId: string;
}

// A rule masks its column name in every table, so the menu finds it by name alone: the checked kind and
// "Not PII" reflect the rule masking this column today, whatever table it names. A new rule is written
// with table `*`; marking again edits the existing rule in place.
function existingMaskRule(ctx: HeaderMenuContext): MaskRule | undefined {
  const lower = ctx.columnName.toLowerCase();
  const rules = maskRulesFor(ctx.connectionId).filter((r) => r.columnName.toLowerCase() === lower);
  return rules.find((r) => r.tableName === '*') ?? rules[0];
}

async function markColumnMaskKind(ctx: HeaderMenuContext, kind: MaskKind): Promise<void> {
  const existing = existingMaskRule(ctx);
  await upsertMaskRule(ctx.connectionId, {
    tableName: existing?.tableName ?? '*',
    columnName: ctx.columnName,
    kind,
    keepHint: true,
    correlate: defaultCorrelateFor(kind),
  });
  // Toggling preview on makes marking a column PII visibly do something. Blocked only while an edit or
  // insert row is staged (`setMaskPreview`'s pending-changes guard); the rule is saved either way, so
  // say why the preview did not also turn on.
  if (!useGridViewStore().setMaskPreview(ctx.tabId, true)) {
    useGridViewStore().setActionError(ctx.tabId, t('studio.grid.menu.markedSensitive.error'));
  }
}

async function clearColumnMask(ctx: HeaderMenuContext): Promise<void> {
  const existing = existingMaskRule(ctx);
  if (existing) await removeMaskRule(ctx.connectionId, existing.id);
}

// Sort asc/desc/Clear sort, Hide column/Show all columns, Copy column name/values.
export function headerMenu(ctx: HeaderMenuContext): MenuItem[] {
  // Computed once: the mark-pii submenu below reads it once per mask kind plus once for "Not
  // PII" (7 reads total) — existingMaskRule does a fresh maskRulesFor()/filter()/find() scan
  // each time, and ctx (and the rules it reads) cannot change between them within one menu build.
  const currentMaskRule = existingMaskRule(ctx);
  return [
    {
      type: 'item',
      id: 'sort-asc',
      label: t('studio.grid.menu.sortAsc.label'),
      run: () =>
        void useGridViewStore().setSort(ctx.tabId, {
          kind: 'structured',
          terms: [{ column: ctx.columnName, direction: 'asc' }],
        }),
    },
    {
      type: 'item',
      id: 'sort-desc',
      label: t('studio.grid.menu.sortDesc.label'),
      run: () =>
        void useGridViewStore().setSort(ctx.tabId, {
          kind: 'structured',
          terms: [{ column: ctx.columnName, direction: 'desc' }],
        }),
    },
    {
      type: 'item',
      id: 'clear-sort',
      label: t('studio.grid.menu.clearSort.label'),
      disabled: ctx.currentSort === null,
      run: () => void useGridViewStore().setSort(ctx.tabId, null),
    },
    { type: 'separator' },
    {
      type: 'item',
      id: 'hide-column',
      label: t('studio.grid.menu.hideColumn.label'),
      // Reuses `setProjection()` as ColumnsMenu.vue does, so there is one "which columns are shown"
      // mechanism. Does not lock out every PK column as ColumnsMenu's checkbox does: hiding one column of a
      // composite key is legitimate (interaction.spec.ts); the real bug (projection walking down to zero
      // columns) is closed below by falling back to null.
      run: () => {
        void useGridViewStore().setProjection(
          ctx.tabId,
          nextProjectionAfterHidingColumn(
            ctx.currentProjection,
            ctx.allColumnNames,
            ctx.columnName,
          ),
        );
      },
    },
    {
      type: 'item',
      id: 'show-all-columns',
      label: t('studio.grid.menu.showAllColumns.label'),
      run: () => void useGridViewStore().setProjection(ctx.tabId, null),
    },
    { type: 'separator' },
    {
      type: 'item',
      id: 'copy-column-name',
      label: t('studio.copy.columnName.label'),
      icon: 'copy',
      run: () => void copyAndAnnounce(ctx.columnName, t('studio.copy.columnName.announce')),
    },
    {
      type: 'item',
      id: 'copy-column-values',
      label: t('studio.copy.columnValues.label'),
      icon: 'copy',
      // Display-only: `onHeaderContextMenu` sets a `column` selection before this menu opens, and
      // `onCopy`'s final branch copies that column's loaded values on Cmd/Ctrl+C.
      shortcut: 'grid.copy',
      run: () =>
        void copyAndAnnounce(ctx.columnValues().join('\n'), t('studio.copy.columnValues.announce')),
    },
    { type: 'separator' },
    {
      type: 'submenu',
      id: 'mark-pii',
      label: t('studio.grid.menu.markSensitive.label'),
      icon: 'shield',
      items: [
        {
          type: 'radio',
          id: 'mask',
          value: currentMaskRule?.kind ?? null,
          items: [
            ...MASK_KIND_OPTIONS.map(
              ({ value: kind, label }): MenuRadioOption => ({
                type: 'option',
                id: `mask-${kind}`,
                value: kind,
                label: t(label),
                run: () => markColumnMaskKind(ctx, kind),
              }),
            ),
            { type: 'separator' },
            {
              type: 'option',
              id: 'mask-none',
              value: null,
              label: t('studio.grid.menu.notSensitive.label'),
              run: () => clearColumnMask(ctx),
            },
          ],
        },
      ],
    },
  ];
}
