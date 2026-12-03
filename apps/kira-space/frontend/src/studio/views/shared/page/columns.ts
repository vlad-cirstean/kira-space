import type { ColumnDescriptor, TabularPage, TypeClass } from '@shared/protocol/page';
import { cellPrefixText, isNull } from '@shared/protocol/page';
import { t } from '@theme/i18n';
import { typeClassColor } from '../../../theme/icons';
import { typeDescription } from '../typeGlossary';

// Exported so SlickGridHost.vue/ConsoleSlickGrid.vue clamp to the floor a measured column gets.
// `minWidth` bounds only an interactive drag, never a width read back from storage, so a column like
// "id" could persist one character wide across a reload.
const MIN_WIDTH = 64;
// Floor for a freshly measured column, separate from MIN_WIDTH (the resize floor: a deliberate narrow
// drag, or a stored width, must stay possible). Short-valued columns ("id", "qty", booleans) measured
// to 64px, ~40px of it chrome and padding, and rendered very narrow. 96 matches DEFAULT_COLUMN_WIDTH.
const MIN_INITIAL_WIDTH = 96;
const MAX_WIDTH = 480;
const CELL_PADDING = 20; // px, both sides combined plus a little breathing room
const SAMPLE_ROWS = 50;
// MAX_WIDTH clamps at 480 px: fewer than 512 chars at the smallest data font.
const MEASURE_BYTES = 512;
// Ceiling on `headerAwareMinWidth`, else `customer_subscription_renewal_reason` would be undraggable
// below ~280px. Covers most real names (42-58px chrome plus ~20 characters); past it ellipsis wins
// and `columnHeaderTooltip` carries the full name.
const MIN_WIDTH_CAP = 200;

// Shared gutter width.
export const GUTTER_WIDTH = 56;
// Fallback when neither a stored nor a measured width exists yet.
export const DEFAULT_COLUMN_WIDTH = 96;
// Pixel overscan budget for KiraSlickGrid's column-overscan clamp (`clampColumnOverscan`); SlickGrid clamps by canvas width.
export const OVERSCAN_PX = 560;

// Keyed by size token: header (`--kira-t-sm`, 11px) and body sample (`--kira-font-size`, 12px) are measured at their own render size.
let measureCtxBySize = new Map<string, CanvasRenderingContext2D>();

function getMeasureCtx(sizeToken = '--kira-font-size'): CanvasRenderingContext2D {
  const cached = measureCtxBySize.get(sizeToken);
  if (cached) return cached;
  const canvas = document.createElement('canvas');
  const ctx = canvas.getContext('2d');
  if (!ctx) throw new Error('2D canvas context is unavailable — cannot measure column widths');
  const root = getComputedStyle(document.documentElement);
  const family = root.getPropertyValue('--kira-font-data').trim() || 'monospace';
  const size = root.getPropertyValue(sizeToken).trim() || '12px';
  ctx.font = `${size} ${family}`;
  measureCtxBySize.set(sizeToken, ctx);
  return ctx;
}

/** Drops the memoized measuring contexts so the next `initialWidths()`/`headerAwareMinWidth()` re-reads
 *  appearance tokens: a font change otherwise leaves unstored columns sized for the old font. Also
 *  drops the `initialWidths`/`initialWidthsByIndex` result caches. */
export function resetMeasureCtx(): void {
  measureCtxBySize = new Map();
  widthsCache = new WeakMap();
  namedWidthsCache = new WeakMap();
}

/** Content-sized widths for a plain string grid: per column the wider of its header (plus
 *  `headerExtra` px of chrome) and the first `sampleRows` cells (plus `cellPadding`), clamped to
 *  [min, max]. Shares this module's canvas measuring, so it follows the appearance tokens. */
export function measureTextColumns(
  headers: readonly string[],
  rows: readonly (readonly (string | null)[])[],
  opts: {
    min: number;
    max: number;
    sampleRows: number;
    cellPadding: number;
    headerExtra: readonly number[];
  },
): number[] {
  const headerCtx = getMeasureCtx('--kira-t-sm');
  const cellCtx = getMeasureCtx();
  const sample = rows.slice(0, opts.sampleRows);
  return headers.map((header, c) => {
    let cells = 0;
    for (const row of sample) {
      const cell = row[c];
      // 200 chars already exceed any max: bounds the work on huge cells.
      if (cell) cells = Math.max(cells, cellCtx.measureText(cell.slice(0, 200)).width);
    }
    const head = headerCtx.measureText(header).width + (opts.headerExtra[c] ?? 0);
    const width = Math.ceil(Math.max(head, cells > 0 ? cells + opts.cellPadding : 0));
    return Math.min(opts.max, Math.max(opts.min, width));
  });
}

/** What a header cell spends before its name gets a pixel, read off slickTheme.css `.slick-header-column`
 *  (`display: flex; gap: var(--kira-s-2)`: each adjacent flex pair gets a 4px gap plus child margins) and
 *  `.slick-sort-indicator`/`.header-key` (measured against `.slick-column-name`'s `scrollWidth`). */
export interface HeaderChrome {
  /** `.slick-header-column`'s own `padding: 0 var(--kira-s-4)`, both sides. */
  padding: number; // 16
  /** Flex gap before `.slick-sort-indicator` (4) + its `width: 14px`, plus the gap before the 0px-at-rest
   *  `.slick-sort-indicator-numbered`; 0 when not sortable (SlickGrid builds neither div). The control is
   *  12px and cancels the numbered badge's gap, so a sortable header spends one 4px gap plus 12px. */
  sortControl: number; // 16 | 0
  /** The flex gap before the PK/FK `.header-key` badge (4) + the badge's own
   *  `margin-left: var(--kira-s-2)` (4) + its rendered content width ("PK"/"FK" at
   *  `--kira-t-xs` in the monospace stack, ~12px) — the gap and the badge's own margin are two
   *  separate spacings, not one. 0 when the column has no PK/FK badge. */
  keyBadge: number; // 20 | 0
}

/** The narrowest this column may ever be drawn without its own header name ellipsising — the flat
 *  MIN_WIDTH floor when that is already enough, and never more than MIN_WIDTH_CAP. Feeds
 *  both a column's initial `width` and its `minWidth` (SlickGridHost.vue) — fixing only the
 *  initial width would leave a drag able to crop the header again. */
export function headerAwareMinWidth(name: string, chrome: HeaderChrome): number {
  const headerText = getMeasureCtx('--kira-t-sm').measureText(name).width;
  return Math.min(
    MIN_WIDTH_CAP,
    Math.max(
      MIN_WIDTH,
      Math.ceil(headerText + chrome.padding + chrome.sortControl + chrome.keyBadge),
    ),
  );
}

// Cached per page in a WeakMap: a resize drag's `patchDataTabState` invalidates the `widths` computed on
// every pointermove, and re-measuring every column over up to 50 sample rows each time is wasteful when
// a resize never changes data. Pages are frozen and reference-stable (as `nameIndexCache`).
//
// Cached by column position, not name: a console result comes from ad-hoc SQL (`SELECT 1 AS x, 2 AS x`),
// so names are not unique and a name-keyed cache let the last duplicate win. Real DB tables never
// duplicate names, so name-keyed `initialWidths` (SlickGridHost.vue) stays correct; `initialWidthsByIndex`
// is the duplicate-safe view ConsoleSlickGrid.vue uses. `namedWidthsCache` is `initialWidths`' second-level
// cache, reference-stable across repeat calls.
let widthsCache = new WeakMap<TabularPage, number[]>();
let namedWidthsCache = new WeakMap<TabularPage, Record<string, number>>();

/** Measures the wider of the header and a sample of the first rows, clamped to
 *  [MIN_INITIAL_WIDTH, MAX_WIDTH] px (not MIN_WIDTH, the resize floor). Positional, parallel to
 *  `page.columns`/`page.chunks`. */
function measuredWidths(page: TabularPage): number[] {
  const cached = widthsCache.get(page);
  if (cached) return cached;

  const ctx = getMeasureCtx();
  const decoder = new TextDecoder();
  const widths: number[] = [];
  const sampleCount = Math.min(SAMPLE_ROWS, page.rowCount);

  for (let c = 0; c < page.columns.length; c++) {
    const column = page.columns[c];
    const chunk = page.chunks[c];
    let max = ctx.measureText(column.name).width;
    for (let r = 0; r < sampleCount; r++) {
      if (isNull(chunk, r)) continue;
      const width = ctx.measureText(cellPrefixText(chunk, r, decoder, MEASURE_BYTES)).width;
      if (width > max) max = width;
    }
    widths.push(Math.min(MAX_WIDTH, Math.max(MIN_INITIAL_WIDTH, Math.round(max + CELL_PADDING))));
  }
  widthsCache.set(page, widths);
  return widths;
}

/** Name-keyed view of `measuredWidths` — correct as long as `page.columns` has no duplicate
 *  names (every real DB table): on a duplicate, the last one measured wins, same as it always has.
 *  `initialWidthsByIndex` below is the duplicate-safe view. Its own cache, so repeat calls for the
 *  same page return the exact same object (not just an equal one) without rebuilding it. */
export function initialWidths(page: TabularPage): Record<string, number> {
  const cached = namedWidthsCache.get(page);
  if (cached) return cached;
  const arr = measuredWidths(page);
  const out: Record<string, number> = {};
  page.columns.forEach((column, i) => {
    out[column.name] = arr[i] as number;
  });
  namedWidthsCache.set(page, out);
  return out;
}

/** Position-keyed view of `measuredWidths`; duplicate column names cannot collide. */
export function initialWidthsByIndex(page: TabularPage): number[] {
  return measuredWidths(page);
}

// Velocity-adaptive, direction-biased row overscan ("runway"). Symmetric overscan gave a fast fling only
// half the buffer ahead of it; this extends the window in the direction of travel only, so the same
// total DOM buys more runway where needed.
//
// BASE_LEAD_PX/BASE_TRAIL_PX equal OVERSCAN_PX so zero velocity yields exactly `Math.ceil(OVERSCAN_PX /
// rowHeight)` rows (see `rowRangeBounds`); every at-rest budget stays unchanged.
//
// LEAD_FRAMES/MAX_LEAD_PX are provisional: no real macOS momentum-scroll velocity is measured yet;
// re-set from `window.__kiraScrollTrace` on real hardware. Extra runway costs compositing memory only
// while flinging. Row-axis runway is tuned independently of OVERSCAN_PX (column-axis clamp).
export const BASE_LEAD_PX = 560;
export const BASE_TRAIL_PX = 560;
/** Provisional (see above): extra lead px granted per px/frame of measured velocity. */
export const LEAD_FRAMES = 6;
/** Provisional (see above): hard ceiling on the lead side regardless of velocity. */
export const MAX_LEAD_PX = 2400;
// The cap is expressed in *cells*, not rows — a wide table (e.g. 61 columns) is
// already close to budgets.spec.ts's < 2 500 DOM-cell bound at rest, so a flat row cap would
// let it blow that budget while a two-column table barely used its own share. Set below the
// existing bound so a wide table's extra lead self-limits well before the DOM-size gate would.
export const CELL_BUDGET = 2200;

// Provisional (like LEAD_FRAMES/MAX_LEAD_PX): no real renderMs-per-cell figure exists yet. PER-CALL cap
// on new (uncached) cells one synchronous SlickGrid `render()` may build, independent of CELL_BUDGET
// (the total mounted window). Sized to keep one render well under a 120 Hz frame; re-set from the
// real-Mac protocol (docs/PERF.md). Used by `kiraSlickGrid.ts`'s `getRenderedRange` override. SlickGrid
// builds every entering row synchronously in one DOM pass, so this hazard is SlickGrid-only.
export const MAX_NEW_CELLS_PER_RENDER = 600;

// Separate per-render cap for runway (beyond strictly visible) growth only; MAX_NEW_CELLS_PER_RENDER stays
// the absolute ceiling. Lowering it grows the runway in small even steps rather than one large step then a
// cliff (variance, not total work), trading against runway convergence (`uncoveredPx`). Equals
// MAX_NEW_CELLS_PER_RENDER (behaviourally neutral) until docs/PERF.md step 4's A/B sets it. Used by
// `kiraSlickGrid.ts`'s `getRenderedRange` override.
export const MAX_NEW_LEAD_CELLS_PER_RENDER = 600;

// Provisional: how long the viewport must go without a native scroll event before a self-scheduled
// catch-up render may run. One firing during a fling lands in the same frame as the scroll-driven render
// and doubles its work (131 of 140 frames in a WebKit repro; docs/HISTORY.md). ~1.5 frames at 60 Hz, ~3 at
// 120 Hz. 0 fires on the next rAF unconditionally. Re-set from the real-Mac A/B (docs/PERF.md).
export const CHASE_QUIET_MS = 24;

export interface RowRangeExtractorConfig {
  baseLeadPx: number;
  baseTrailPx: number;
  leadFrames: number;
  maxLeadPx: number;
  cellBudget: number;
}

/**
 * Row-axis budget arithmetic: a pixel budget (velocity-adaptive, direction-biased, cell-capped) reduced
 * to inclusive row bounds. Shared with `kiraSlickGrid.ts`'s `getRenderedRange` override so the
 * arithmetic is not restated. `range` keeps the three-field shape of the old `rangeExtractor` API.
 * `direction`/`velocityPxPerFrame` come from KiraSlickGrid's scroll-velocity sampler. `mountedColumnCount`
 * divides the budget, read from the column virtualizer so a wide table's cap tightens with the columns
 * actually mounted, not the total.
 */
export function rowRangeBounds(
  range: { startIndex: number; endIndex: number; count: number },
  rowHeight: number,
  /** |Δoffset| since the previous scroll event, in px. 0 at rest. */
  velocityPxPerFrame: number,
  /** Sign of the scroll delta: 1 forward (toward endIndex/down), -1 backward (up), 0 at rest. */
  direction: 1 | -1 | 0,
  mountedColumnCount: number,
  cfg: RowRangeExtractorConfig,
): { start: number; end: number } {
  if (range.count <= 0) return { start: 0, end: -1 };

  const trailRows = Math.ceil(cfg.baseTrailPx / rowHeight);
  const leadBaselineRows = Math.ceil(cfg.baseLeadPx / rowHeight);
  // Clamped below at `cfg.baseLeadPx`, so at zero velocity this equals it exactly (`extraLeadRows === 0`),
  // whatever the budget math below does.
  const leadPxWanted = Math.min(
    cfg.maxLeadPx,
    Math.max(cfg.baseLeadPx, cfg.baseLeadPx + velocityPxPerFrame * cfg.leadFrames),
  );
  const leadRowsWanted = Math.ceil(leadPxWanted / rowHeight);
  const extraLeadRows = Math.max(0, leadRowsWanted - leadBaselineRows);

  // The baseline (both sides, leadBaselineRows === trailRows) is always granted in full, exactly
  // like today — only the *extra* velocity-driven lead is budget-capped, and only on the lead side.
  const visibleRows = range.endIndex - range.startIndex + 1;
  const budgetRows = Math.floor(cfg.cellBudget / Math.max(1, mountedColumnCount));
  const grantedExtraLeadRows = Math.max(
    0,
    Math.min(extraLeadRows, budgetRows - visibleRows - trailRows - leadBaselineRows),
  );
  const leadRows = leadBaselineRows + grantedExtraLeadRows;

  const [startRows, endRows] = direction < 0 ? [leadRows, trailRows] : [trailRows, leadRows];
  const start = Math.max(range.startIndex - startRows, 0);
  const end = Math.min(range.endIndex + endRows, range.count - 1);
  return { start, end };
}

// Type-aware right-alignment for numerics.
export function alignmentFor(descriptor: ColumnDescriptor): 'left' | 'right' {
  return descriptor.typeClass === 'number' ? 'right' : 'left';
}

/** The display order: stored order filtered to live columns, then any new columns appended. */
// A Set, not `kept.includes`: `resolveColumnOrder` is called per cell by `displayCell`/`rowSnapshot`, and
// an O(cols^2) scan made a full-page copy ~600,000 such calls, an unrecoverable hang. Memoized per
// (page, stored) (pages are frozen and reference-stable) so repeat calls are O(1).
const columnOrderCache = new WeakMap<TabularPage, WeakMap<object, string[]>>();
// A stable, non-null key so `resolveColumnOrder(page, null)` — the common case — shares one cache
// slot per page rather than never hitting the cache at all (null can't be a WeakMap key).
const NULL_STORED_KEY: object = {};

export function resolveColumnOrder(page: TabularPage, stored: string[] | null): string[] {
  const key: object = stored ?? NULL_STORED_KEY;
  let perPage = columnOrderCache.get(page);
  if (!perPage) {
    perPage = new WeakMap();
    columnOrderCache.set(page, perPage);
  }
  const cached = perPage.get(key);
  if (cached) return cached;

  const names = page.columns.map((c) => c.name);
  let result: string[];
  if (!stored) {
    result = names;
  } else {
    const known = new Set(names);
    const kept = stored.filter((n) => known.has(n));
    const keptSet = new Set(kept);
    const missing = names.filter((n) => !keptSet.has(n));
    result = [...kept, ...missing];
  }
  perPage.set(key, result);
  return result;
}

// Pages are frozen and reference-stable, so a WeakMap keyed by page memoises the name -> index lookup
// once per page, keeping it O(1) on the render path.
const nameIndexCache = new WeakMap<TabularPage, Map<string, number>>();

function nameIndexFor(page: TabularPage): Map<string, number> {
  let map = nameIndexCache.get(page);
  if (!map) {
    map = new Map(page.columns.map((c, i) => [c.name, i]));
    nameIndexCache.set(page, map);
  }
  return map;
}

/** Display position -> index into page.columns/page.chunks. -1 when the name is gone. */
export function pageColumnIndexFor(page: TabularPage, order: string[], displayCol: number): number {
  const name = order[displayCol];
  if (name === undefined) return -1;
  return nameIndexFor(page).get(name) ?? -1;
}

// The column-header tooltip content the data tab and console grids share. The
// generated type explanation (`body`) and the DB comment (`note`) stay separate so the tooltip
// stacks them; `tags` carry the key/nullability facts DESCRIBE knows. `dataType` is passed in
// rather than read off `col`: the data tab overlays a DESCRIBE-derived type the console lacks.
export interface ColumnTipFacts {
  comment?: string | null;
  key?: 'PK' | 'FK' | null;
  /** From DESCRIBE only; null/undefined when unknown (console results). */
  nullable?: boolean | null;
  generated?: boolean;
}
export interface ColumnTooltipParts {
  title: string;
  meta?: string;
  metaColor?: string;
  tags?: string[];
  body?: string;
  note?: { label: string; text: string };
}
export function columnHeaderTooltip(
  col: { name: string; typeClass: TypeClass },
  dataType: string,
  facts: ColumnTipFacts = {},
): ColumnTooltipParts {
  const tags: string[] = [];
  if (facts.key === 'PK') tags.push(t('studio.definition.primaryKey.label'));
  else if (facts.key === 'FK') tags.push(t('studio.definition.foreignKey.label'));
  if (facts.nullable === false) tags.push(t('studio.definition.notNull.label'));
  else if (facts.nullable === true) tags.push(t('studio.definition.nullable.label'));
  if (facts.generated) tags.push(t('studio.cellEditor.readOnly.generated.label'));
  const comment = facts.comment?.trim();
  return {
    title: col.name,
    meta: dataType || undefined,
    metaColor: typeClassColor(col.typeClass) || undefined,
    tags: tags.length > 0 ? tags : undefined,
    body: (dataType ? typeDescription(dataType) : null) || undefined,
    note: comment ? { label: t('common.comment.label'), text: comment } : undefined,
  };
}

// DOM attributes a header cell's tooltip formatter spreads onto its element; shared by SlickGridHost.vue/ConsoleSlickGrid.vue.
export function tooltipAttrs(content: ColumnTooltipParts): Record<string, string> {
  const plain = [
    content.title,
    content.meta,
    ...(content.tags ?? []),
    content.body,
    content.note?.label,
    content.note?.text,
  ]
    .filter((v): v is string => !!v)
    .join('\n');
  return {
    'data-kira-tip': plain,
    'data-kira-tip-parts': JSON.stringify(content),
    'aria-label': plain,
  };
}
