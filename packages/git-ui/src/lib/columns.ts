/** SlickGrid column definitions and the `CustomDataView` adapter: three methods, only for rendered rows; each
 *  `CommitRecord` is materialized and discarded. `enableHtmlRendering: false`: formatters return real elements, so
 *  `<script>` in a subject is text. */
import type { CommitRecord, CommitStore, DecorationRef, RowPlan } from '@kira/git-core';
import type { ChangeRequestRecord } from '@kira/git-ipc';
import { formatAbsoluteUtc, formatAgeCompact } from '@workbench/behaviour/format';
import type { Column, CustomDataView, Formatter, ItemMetadata } from 'slickgrid';
import type { ColumnWidths, DateFormat } from '../state/viewState.ts';
import { buildChangeRequestBadge, buildRefBadges } from './refBadges.ts';
import { splitHighlights } from './searchHighlight.ts';

/** `field:` must be a valid dotted `CommitRecord` path (`Column<T>.field` is typed against leaf paths); formatters
 *  read `dataContext`, so the choice is arbitrary. */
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

/** In-place subject highlight; `pattern()` is re-read every render, so `CommitGrid.vue` invalidates rows on
 *  `searchGeneration` instead of rebuilding columns. `undefined` means nothing to highlight. */
export interface MessageSearchContext {
  readonly pattern: () => RegExp | undefined;
}

const NO_SEARCH_CONTEXT: MessageSearchContext = { pattern: () => undefined };

/** Message column's PR accessor, re-read every render; `changeRequestsFor` returns `undefined` for every
 *  nothing-to-show outcome (see `ChangeRequestState.bySha`). */
export interface ChangeRequestContext {
  readonly changeRequestsFor: (sha: string) => readonly ChangeRequestRecord[] | undefined;
}

const NO_PR_CONTEXT: ChangeRequestContext = { changeRequestsFor: () => undefined };

/** Placeholder accessors. `labelFor` maps `groupIndex` to the branch name for "N more commits on X"; `undefined` for
 *  the synthetic `other` group (branch-less wording). */
export interface CollapsedRowContext {
  readonly plan: () => RowPlan;
  readonly labelFor: (groupIndex: number) => string | undefined;
}

/** Permissive stand-in `RowPlan` for the default (no `GraphOrderState`): never asserts out of range; every entry is
 *  an ordinary `'commit'`. */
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

/** Message cell: a decorated row (ref or PR badge) is a 2-row grid, badge line over subject; a plain row is one flex
 *  line. Only the subject ellipsizes. Search splits via `splitHighlights` into text nodes and `bg-search-match`
 *  spans; `textContent` everywhere, so no escaping. */
function messageFormatter(
  ctx: MessageSearchContext,
  changeRequestCtx: ChangeRequestContext = NO_PR_CONTEXT,
  collapsedCtx: CollapsedRowContext = NO_COLLAPSED_ROW_CONTEXT,
): Formatter<CommitRecord> {
  return (row, _cell, _value, _columnDef, dataContext) => {
    const cell = document.createElement('span');
    cell.className = CELL_MESSAGE_CLASS;

    // Placeholder message cell: chevron + "N more commits on X", never badge/subject (a contracted range has no
    // single subject).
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

/** Author/date are empty for a placeholder: a contracted range has no single author. */
function authorFormatter(
  collapsedCtx: CollapsedRowContext = NO_COLLAPSED_ROW_CONTEXT,
): Formatter<CommitRecord> {
  return (row, _cell, _value, _columnDef, dataContext) => {
    if (collapsedCtx.plan().entryAt(row).kind === 'collapsed')
      return textCell('', CELL_AUTHOR_CLASS);
    return textCell(dataContext.author.name, CELL_AUTHOR_CLASS);
  };
}

/** `ctx.dateFormat`/`ctx.now` are accessors so one `Column[]` renders the current format on every re-render;
 *  `CommitGrid.vue` never rebuilds columns to flip it. */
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

/** Widths `CommitGrid.vue` computes first: `messageWidth` is the host width left over; others come from `viewState`
 *  or `DEFAULT_COLUMN_WIDTHS`. `laneCount` is for the graph formatter. */
export interface ColumnWidthInputs extends ColumnWidths {
  readonly laneCount: number;
  readonly messageWidth: number;
}

/** With the detail pane open `author`/`date` are dropped: `CommitMeta.vue` shows them, and `CommitGrid.vue` stops
 *  subtracting their widths so the subject gets the room. */
export interface BuildColumnsOptions {
  readonly compact?: boolean;
}

/** Column definitions in display order. `message` is not resizable (remaining width); `graph`/`author`/`date` resize
 *  via `CommitGrid.vue`'s drag handles (`showColumnHeader: false`), written back by `grid.setColumns(...)`.
 *  `options.compact` omits the others entirely, so no handle or hit target exists. */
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
      // SlickGrid defaults `minWidth: 30` for columns declaring none; a one-lane graph is 17-30px, so the floor left
      // a permanent horizontal scrollbar. `0`, not `undefined`: `updateColumnProps()` clamps on `m.minWidth &&`.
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

/** `getItemMetadata`'s `cssClasses` (`selected` from `SelectionState`, `head`/`stash` from `decorationAt`) and
 *  `height` under `enableVariableRowHeight`; `expandedRowHeight`/`changeRequestsFor` only come from `CommitGrid.vue`.
 *  `plan` translates display row to store row once at the top. */
interface RowMetadataContext {
  readonly store: CommitStore;
  readonly plan: () => RowPlan;
  readonly isSelected: (row: number) => boolean;
  readonly expandedRowHeight?: () => number;
  readonly changeRequestsFor?: (sha: string) => readonly ChangeRequestRecord[] | undefined;
}

/** Whether the row renders a badge strip, as `messageFormatter` decides, without DOM; every decoration kind has a
 *  badge, so `decoration.length > 0` suffices. */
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
    // A placeholder never carries badges nor `kira-row-selected`/`-stash`: `entry.storeRow` is only its first
    // contracted row, so `decorationAt`/`isSelected` are not consulted.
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

/** SlickGrid's height-index rebuild calls `getItem` for every loaded row; materializing each commit cost hundreds of
 *  ms on large history, so the record is built on first field read. */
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

/** The whole library contract. `getItem` calls `store.commitAt(row)` fresh; `row` is a display row (reordered), so
 *  both methods translate through `plan().storeRowAt`. */
export type CommitDataViewDeps = RowMetadataContext;

export function createCommitDataView(deps: CommitDataViewDeps): CustomDataView<CommitRecord> {
  return {
    getLength: () => deps.plan().length,
    getItem: (row: number) => lazyCommit(deps.store, deps.plan().storeRowAt(row)),
    getItemMetadata: (row: number) => rowMetadata(deps, row),
  };
}
