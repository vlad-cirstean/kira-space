/**
 * SlickGrid column definitions and the `CustomDataView` adapter: three methods, called only for rows the
 * grid renders, each `CommitRecord` materialized and discarded (`getItem` is never memoized).
 *
 * The graph column's formatter comes from the caller (`CommitGrid.vue` via `createGraphFormatter` in
 * `graphColumn.ts`): it needs a `LayoutStore` and `CommitStore` closed over per grid instance, which this
 * stateless module does not hold. The message column renders the subject, preceded by `refBadges.ts`'s
 * inline badge strip when the row has decorations.
 *
 * `enableHtmlRendering: false` (set by `CommitGrid.vue`) means every formatter returns a real
 * `HTMLElement`/`SVGElement`, never a string; the library enforces it, so `<script>` in a subject is text.
 */
import type { CommitRecord, CommitStore, DecorationRef, RowPlan } from '@kira/git-core';
import type { ChangeRequestRecord } from '@kira/git-ipc';
import { formatAbsoluteUtc, formatAgeCompact } from '@workbench/behaviour/format';
import type { Column, CustomDataView, Formatter, ItemMetadata } from 'slickgrid';
import type { ColumnWidths, DateFormat } from '../state/viewState.ts';
import { buildChangeRequestBadge, buildRefBadges } from './refBadges.ts';
import { splitHighlights } from './searchHighlight.ts';

/** Every field a column's `field:` must name is a valid dotted path into `CommitRecord`
 *  (SlickGrid's `Column<T>.field` is typed against `T`'s own leaf paths); formatters here read
 *  `dataContext` directly and ignore `value`, so which leaf each column claims is otherwise
 *  arbitrary — chosen for readability, not because the formatter uses it. */
const GRAPH_COLUMN_ID = 'graph';
const MESSAGE_COLUMN_ID = 'message';
const AUTHOR_COLUMN_ID = 'author';
const DATE_COLUMN_ID = 'date';

function isStashDecoration(ref: DecorationRef): boolean {
  return ref.kind === 'stash';
}

// `kira-cell-date` stays as a runtime class: tests and the width probe read it.
const CELL_TEXT_CLASS = 'truncate';
const CELL_AUTHOR_CLASS = `text-muted-foreground ${CELL_TEXT_CLASS}`;
const CELL_DATE_CLASS = `kira-cell-date tabular-nums text-muted-foreground ${CELL_TEXT_CLASS}`;
// The message cell is a 2-row grid when the row has badges: badge line over the subject.
const CELL_MESSAGE_CLASS = 'kira-cell-message flex items-center gap-1 min-w-0 overflow-hidden';
const CELL_MESSAGE_BADGES_CLASS =
  'kira-cell-message grid grid-rows-[var(--kira-graph-h-xs)_1fr] items-center min-w-0 overflow-hidden';
const CELL_MESSAGE_COLLAPSED_CLASS = CELL_MESSAGE_CLASS;
const SUBJECT_CLASS = 'min-w-0 flex-1 truncate';
// Grid track 2 under the badge line; `flex-1` is inert there.
const SUBJECT_BADGED_CLASS = 'row-start-2';
const SUBJECT_STASH_CLASS = `${SUBJECT_CLASS} italic`;
const BADGES_ROW_CLASS = 'row-start-1 flex items-center gap-1 min-w-0 overflow-hidden';
const SUBJECT_COLLAPSED_CLASS = `${SUBJECT_CLASS} italic text-muted-foreground`;

function textCell(text: string, className: string): HTMLSpanElement {
  const span = document.createElement('span');
  span.className = className;
  span.textContent = text;
  return span;
}

/** The subject's in-place search highlight. `pattern()` is re-read every render pass, so `CommitGrid.vue`
 *  calls `invalidateAllRows()`/`render()` on `search.searchGeneration` instead of rebuilding the column
 *  model. `undefined` means no query to highlight (empty box, refs-only scope, no `search` prop), not
 *  "clear the previous highlight": nothing here retains state across passes. */
export interface MessageSearchContext {
  readonly pattern: () => RegExp | undefined;
}

const NO_SEARCH_CONTEXT: MessageSearchContext = { pattern: () => undefined };

/** The message column's accessor onto a row's PR(s), re-read every render pass like `MessageSearchContext`,
 *  so `CommitGrid.vue` only re-renders (`pr.generation` watcher) on a new resolution. `changeRequestsFor`
 *  returns `undefined` for every nothing-to-show outcome (unresolved, in-flight, `disabled`, `unavailable`,
 *  resolved-with-none); see `ChangeRequestState.bySha`. */
export interface ChangeRequestContext {
  readonly changeRequestsFor: (sha: string) => readonly ChangeRequestRecord[] | undefined;
}

const NO_PR_CONTEXT: ChangeRequestContext = { changeRequestsFor: () => undefined };

/** Placeholder accessors: `plan` lets formatters and `rowMetadata` ask `entryAt(row).kind` without a copy
 *  of the re-read convention per site; `labelFor` turns a `RowPlanEntry.groupIndex` into the branch name for
 *  "N more commits on X" (`RowPlan.groupKeyAt` exposes only the raw key). `undefined` for the synthetic
 *  `other` group (index `tips.length`, no `TipRef`): `collapsedMessageText` uses branch-less wording. */
export interface CollapsedRowContext {
  readonly plan: () => RowPlan;
  readonly labelFor: (groupIndex: number) => string | undefined;
}

/** A default's own permissive stand-in for a real `RowPlan` — unlike `identityRowPlan(0)`, it
 *  never asserts out of range, since a caller using the default (no real `GraphOrderState`
 *  attached) may still call a formatter with any row `getLength`/`SlickGrid` gave it; every entry
 *  reads as an ordinary `'commit'` row. */
const PERMISSIVE_PLAN: RowPlan = {
  length: Number.MAX_SAFE_INTEGER,
  revision: 0,
  storeLength: Number.MAX_SAFE_INTEGER,
  entryAt: (displayRow) => ({
    kind: 'commit',
    storeRow: displayRow,
    groupIndex: 0,
    hiddenCount: 0,
  }),
  storeRowAt: (displayRow) => displayRow,
  displayRowOf: (storeRow) => storeRow,
  containingDisplayRow: (storeRow) => storeRow,
  groupKeyAt: () => 'identity',
};

const NO_COLLAPSED_ROW_CONTEXT: CollapsedRowContext = {
  plan: () => PERMISSIVE_PLAN,
  labelFor: () => undefined,
};

/** "a chevron, then `47 more commits on feature/x`"; the label clause is dropped for the `other` group
 *  (no branch name) rather than printing a placeholder. */
export function collapsedMessageText(hiddenCount: number, label: string | undefined): string {
  const commits = hiddenCount === 1 ? 'commit' : 'commits';
  return label === undefined
    ? `${hiddenCount} more ${commits}`
    : `${hiddenCount} more ${commits} on ${label}`;
}

/** The message cell: a decorated row (ref or PR badge) is a 2-row grid, badge line (`BADGES_ROW_CLASS`,
 *  `refBadges.ts` strip then `buildChangeRequestBadge`) over the subject; a plain row is one flex line with
 *  no empty track. Only the subject ellipsizes. With a search pattern it splits via `splitHighlights` into
 *  text nodes and `bg-search-match` spans; `textContent` everywhere means no escaping is needed. */
function messageFormatter(
  ctx: MessageSearchContext,
  changeRequestCtx: ChangeRequestContext = NO_PR_CONTEXT,
  collapsedCtx: CollapsedRowContext = NO_COLLAPSED_ROW_CONTEXT,
): Formatter<CommitRecord> {
  return (row, _cell, _value, _columnDef, dataContext) => {
    const cell = document.createElement('span');
    cell.className = CELL_MESSAGE_CLASS;

    // Placeholder message cell: chevron + "N more commits on X", never badge/subject (a contracted range has no single subject).
    const entry = collapsedCtx.plan().entryAt(row);
    if (entry.kind === 'collapsed') {
      cell.className = CELL_MESSAGE_COLLAPSED_CLASS;
      cell.dataset.testid = 'graph-collapsed-row';
      cell.dataset.groupKey = collapsedCtx.plan().groupKeyAt(row);
      // Right chevron only: a placeholder always means "collapsed" (expanding replaces the row), so no expanded glyph.
      const chevron = document.createElement('span');
      chevron.className = 'codicon codicon-chevron-right shrink-0';
      chevron.setAttribute('aria-hidden', 'true');
      cell.appendChild(chevron);
      const text = document.createElement('span');
      text.className = SUBJECT_COLLAPSED_CLASS;
      text.textContent = collapsedMessageText(
        entry.hiddenCount,
        collapsedCtx.labelFor(entry.groupIndex),
      );
      cell.appendChild(text);
      return cell;
    }

    const badges = buildRefBadges(dataContext.decoration);
    // The PR badge shares the row-1 strip, after the ref badges.
    const prs = changeRequestCtx.changeRequestsFor(dataContext.sha);
    const prBadge = prs !== undefined ? buildChangeRequestBadge(prs) : null;
    if (badges !== null || prBadge !== null) {
      // `rowMetadata` makes the same decoration-or-PR check to give this row the taller height.
      cell.className = CELL_MESSAGE_BADGES_CLASS;
      const badgesRow = document.createElement('span');
      badgesRow.className = BADGES_ROW_CLASS;
      if (badges !== null) badgesRow.appendChild(badges);
      if (prBadge !== null) badgesRow.appendChild(prBadge);
      cell.appendChild(badgesRow);
    }

    const subject = document.createElement('span');
    subject.dataset.testid = 'message-subject';
    subject.className = dataContext.decoration.some(isStashDecoration)
      ? SUBJECT_STASH_CLASS
      : SUBJECT_CLASS;
    if (cell.className === CELL_MESSAGE_BADGES_CLASS) subject.classList.add(SUBJECT_BADGED_CLASS);
    const pattern = ctx.pattern();
    if (pattern === undefined) {
      subject.textContent = dataContext.subject;
    } else {
      for (const run of splitHighlights(dataContext.subject, pattern)) {
        if (!run.matched) {
          subject.appendChild(document.createTextNode(run.text));
          continue;
        }
        const hit = document.createElement('span');
        hit.className = 'bg-search-match rounded-kira-sm';
        hit.textContent = run.text;
        subject.appendChild(hit);
      }
    }
    cell.appendChild(subject);

    return cell;
  };
}

/** Author/date cells are empty for a placeholder: a contracted range has no single author, and the newest
 *  hidden commit's would read as fact about the row. A function because it needs `collapsedCtx.plan()`,
 *  closed over per grid instance like every formatter here. */
function authorFormatter(
  collapsedCtx: CollapsedRowContext = NO_COLLAPSED_ROW_CONTEXT,
): Formatter<CommitRecord> {
  return (row, _cell, _value, _columnDef, dataContext) => {
    if (collapsedCtx.plan().entryAt(row).kind === 'collapsed')
      return textCell('', CELL_AUTHOR_CLASS);
    return textCell(dataContext.author.name, CELL_AUTHOR_CLASS);
  };
}

/** `ctx.dateFormat`/`ctx.now` are accessors, not values, so a single `Column[]` array built once
 *  keeps rendering the *current* format on every SlickGrid-triggered re-render — `CommitGrid.vue`
 *  toggles the underlying ref and calls `invalidateAllRows()`/`render()`, it never rebuilds the
 *  column definitions just to flip a date format. */
export interface DateFormatterContext {
  readonly dateFormat: () => DateFormat;
  readonly now: () => number;
}

function dateFormatter(
  ctx: DateFormatterContext,
  collapsedCtx: CollapsedRowContext = NO_COLLAPSED_ROW_CONTEXT,
): Formatter<CommitRecord> {
  return (row, _cell, _value, _columnDef, dataContext) => {
    // Same empty-for-a-placeholder rule: no single date either.
    if (collapsedCtx.plan().entryAt(row).kind === 'collapsed') return textCell('', CELL_DATE_CLASS);
    const timestamp = dataContext.author.timestamp;
    const text =
      ctx.dateFormat() === 'absolute'
        ? formatAbsoluteUtc(timestamp)
        : formatAgeCompact(timestamp, ctx.now());
    return textCell(text, CELL_DATE_CLASS);
  };
}

/** Explicit widths `CommitGrid.vue` computes before building columns: `messageWidth` is the host width left
 *  after the other columns; `graph`/`author`/`date` come from persisted `viewState` (or
 *  `DEFAULT_COLUMN_WIDTHS` on first mount). `laneCount` is still needed by the graph *formatter* to draw lanes. */
export interface ColumnWidthInputs extends ColumnWidths {
  readonly laneCount: number;
  readonly messageWidth: number;
}

/** With the detail pane open, `author`/`date` are dropped: `CommitMeta.vue` already shows them, so keeping
 *  them duplicates facts and starves `message`. `CommitGrid.vue` stops subtracting
 *  `widths.author + widths.date` from `computeMessageWidth` in this mode, so the freed width goes to the subject. */
export interface BuildColumnsOptions {
  readonly compact?: boolean;
}

/** Builds the column definitions in display order. `message` is not user-resizable (remaining width,
 *  recomputed by `CommitGrid.vue` on resize). `graph`/`author`/`date` resize via `CommitGrid.vue`'s own drag
 *  handles (`showColumnHeader: false` costs SlickGrid's built-in handles; `resizable: false` governs only
 *  the header-row handle this grid never shows), written back through `grid.setColumns(...)`; calling this
 *  again with new widths is the single source of the column model. `graphFormatter` and geometry
 *  (`graphColumn.ts`/`rowSvg.ts`) are built once per grid instance and passed in. `searchCtx` defaults to
 *  "no highlight". `options.compact` returns only `graph`/`message`: `author`/`date` are omitted, not
 *  hidden, so no resize handle or hit target exists for an unrendered column. */
export function buildColumns(
  widths: ColumnWidthInputs,
  dateCtx: DateFormatterContext,
  graphFormatter: Formatter<CommitRecord>,
  searchCtx: MessageSearchContext = NO_SEARCH_CONTEXT,
  changeRequestCtx: ChangeRequestContext = NO_PR_CONTEXT,
  options: BuildColumnsOptions = {},
  collapsedCtx: CollapsedRowContext = NO_COLLAPSED_ROW_CONTEXT,
): Column<CommitRecord>[] {
  const columns: Column<CommitRecord>[] = [
    {
      id: GRAPH_COLUMN_ID,
      field: 'sha',
      name: '',
      width: widths.graph,
      // SlickGrid defaults `minWidth: 30` (`_columnDefaults`, applied by `updateColumnProps()` on every
      // `setColumns()`) to any column not declaring one, `graph` included. A one-lane (or zero-lane,
      // pre-layout) repo's true width (`graphColumnWidth`, `geometry.ts`) is 17-30px, so that hidden
      // floor rendered the column wider than `computeMessageWidth` accounted for, leaving a permanent
      // horizontal scrollbar. `0`, not `undefined`: `updateColumnProps()` clamps on `m.minWidth &&`,
      // so only a falsy value disables it.
      minWidth: 0,
      resizable: false,
      sortable: false,
      focusable: false,
      selectable: false,
      cssClass: 'kira-cell-graph',
      formatter: graphFormatter,
    },
    {
      id: MESSAGE_COLUMN_ID,
      field: 'subject',
      name: '',
      width: widths.messageWidth,
      minWidth: 0, // see `graph`'s own comment above — same hidden SlickGrid floor, same fix.
      resizable: false,
      sortable: false,
      focusable: false,
      selectable: false,
      formatter: messageFormatter(searchCtx, changeRequestCtx, collapsedCtx),
    },
  ];
  if (options.compact) return columns;
  columns.push(
    {
      id: AUTHOR_COLUMN_ID,
      field: 'author.name',
      name: '',
      width: widths.author,
      minWidth: 0, // see `graph`'s own comment above — same hidden SlickGrid floor, same fix.
      resizable: false,
      sortable: false,
      focusable: false,
      selectable: false,
      formatter: authorFormatter(collapsedCtx),
    },
    {
      id: DATE_COLUMN_ID,
      field: 'author.timestamp',
      name: '',
      width: widths.date,
      minWidth: 0, // see `graph`'s own comment above — same hidden SlickGrid floor, same fix.
      resizable: false,
      sortable: false,
      focusable: false,
      selectable: false,
      formatter: dateFormatter(dateCtx, collapsedCtx),
    },
  );
  return columns;
}

/** `getItemMetadata`'s `cssClasses`: `selected` from `SelectionState` (not SlickGrid's `RowSelectionModel`;
 *  see `CommitGrid.vue`), `head`/`stash` from `decorationAt`, the single source, never a guess from the
 *  subject line, which an ordinary commit could match.
 *
 *  Also `getItemMetadata`'s `height` under `enableVariableRowHeight`. `expandedRowHeight`/`changeRequestsFor`
 *  are optional so callers needing only the class behaviour keep compiling; only `CommitGrid.vue` passes them.
 *
 *  `plan` translates the incoming display row into the store row every other field reads;
 *  `isSelected`/`changeRequestsFor` take a store row (`SelectionState`'s coordinate system), so
 *  `rowMetadata` translates once at its top instead of pushing that onto callers. */
interface RowMetadataContext {
  readonly store: CommitStore;
  readonly plan: () => RowPlan;
  readonly isSelected: (row: number) => boolean;
  readonly expandedRowHeight?: () => number;
  readonly changeRequestsFor?: (sha: string) => readonly ChangeRequestRecord[] | undefined;
}

/** Whether row `row` renders a ref/PR badge strip: the condition `messageFormatter` uses to build
 *  `BADGES_ROW_CLASS`'s row, recomputed without DOM. `planBadges`' exhaustive `badgeSpecFor` switch gives
 *  every decoration kind (`head` included) a visible badge, so `decoration.length > 0` is a complete proxy. */
function rowHasBadges(
  ctx: RowMetadataContext,
  row: number,
  decoration: readonly DecorationRef[],
): boolean {
  if (decoration.length > 0) return true;
  if (ctx.changeRequestsFor === undefined) return false;
  const sha = ctx.store.shaAt(row);
  return (ctx.changeRequestsFor(sha)?.length ?? 0) > 0;
}

function rowMetadata(ctx: RowMetadataContext, displayRow: number): ItemMetadata | null {
  const entry = ctx.plan().entryAt(displayRow);
  if (entry.kind === 'collapsed') {
    // "the compact height... A placeholder never carries badges" — nor is it ever
    // `kira-row-selected`/`-stash`: `entry.storeRow` is only the placeholder's first
    // contracted row (a shape `getItem` needs), not a fact about the placeholder
    // itself, so `store.decorationAt`/`isSelected` are never consulted for it.
    return { cssClasses: 'kira-row-collapsed' };
  }
  const row = entry.storeRow;
  const classes: string[] = [];
  if (ctx.isSelected(row)) classes.push('kira-row-selected');
  const decoration = ctx.store.decorationAt(row);
  if (decoration.some(isStashDecoration)) classes.push('kira-row-stash');
  const hasBadges = ctx.expandedRowHeight !== undefined && rowHasBadges(ctx, row, decoration);
  if (classes.length === 0 && !hasBadges) return null;
  return {
    cssClasses: classes.length > 0 ? classes.join(' ') : undefined,
    height: hasBadges ? ctx.expandedRowHeight?.() : undefined,
  };
}

/** SlickGrid's row-height index rebuild calls `getItem` for every loaded row (to hand the item to
 *  `rowHeightProvider`, which the default provider ignores). Materializing each commit there cost
 *  hundreds of ms per rebuild on a large history, so the record is built on first field read —
 *  formatters only ever read the rows actually rendered. */
function lazyCommit(store: CommitStore, row: number): CommitRecord {
  let record: CommitRecord | undefined;
  const load = (): CommitRecord => {
    record ??= store.commitAt(row);
    return record;
  };
  return {
    get sha() {
      return load().sha;
    },
    get parents() {
      return load().parents;
    },
    get author() {
      return load().author;
    },
    get committer() {
      return load().committer;
    },
    get subject() {
      return load().subject;
    },
    get decoration() {
      return load().decoration;
    },
  };
}

/**
 * The whole contract with the library, three methods. `getItem` calls `store.commitAt(row)` fresh each
 * time, with no cache, so nothing holds a materialized row longer than one formatter pass.
 * `getLength`/`isSelected` are accessors so the view always answers with current store/selection state.
 *
 * `row` is SlickGrid's display row (`plan().length` long, possibly reordered from arrival order).
 * `getItem`/`getItemMetadata` translate through `plan().storeRowAt` before touching the store.
 */
export type CommitDataViewDeps = RowMetadataContext;

export function createCommitDataView(deps: CommitDataViewDeps): CustomDataView<CommitRecord> {
  return {
    getLength: () => deps.plan().length,
    getItem: (row: number) => lazyCommit(deps.store, deps.plan().storeRowAt(row)),
    getItemMetadata: (row: number) => rowMetadata(deps, row),
  };
}
