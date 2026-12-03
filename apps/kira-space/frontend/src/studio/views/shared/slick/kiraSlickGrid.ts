import type { Column, SlickEvent } from 'slickgrid';
import { SlickGrid } from 'slickgrid';
import {
  BASE_LEAD_PX,
  BASE_TRAIL_PX,
  CELL_BUDGET,
  CHASE_QUIET_MS,
  LEAD_FRAMES,
  MAX_LEAD_PX,
  MAX_NEW_CELLS_PER_RENDER,
  MAX_NEW_LEAD_CELLS_PER_RENDER,
  OVERSCAN_PX,
  rowRangeBounds,
} from '../page/columns';
import type { RowHandle } from './dataSource';
import * as scrollTrace from './scrollTrace';

// Shared here because a views/<kind>/* file may not import another, and ConsoleSlickGrid.vue needs this class unmodified.

// main.ts's `declare global` is the source of truth; the unit-test program needs its own copy.
declare global {
  interface Window {
    __kiraGridScrollWorkStart?: (t: number) => void;
    __kiraGridTuning?: {
      /** Overrides columns.ts's CHASE_QUIET_MS per chase callback; 0 fires on the next rAF (real-Mac A/B, docs/PERF.md). */
      chaseQuietMsOverride?: number;
      /** `false` drops the per-frame gate, leaving the wall-clock one (see `scheduleChase`); `chaseQuietMsOverride = 0` disables both. */
      chaseFrameGateOverride?: boolean;
      /** Read by SlickGridHost.vue's velocity sampler; declared here because declaration merging needs main.ts's shape. */
      freshVelocitySampleOverride?: boolean;
    };
  }
}

export interface KiraSlickVelocity {
  pxPerFrame: number;
  direction: 1 | -1 | 0;
}

/** Rows in `[start, end]` outside `[prevStart, prevEnd]`, the span `cleanupRows` keeps in SlickGrid's `rowsCache`. */
export function countNewRows(
  start: number,
  end: number,
  prevStart: number,
  prevEnd: number,
): number {
  if (end < start) return 0;
  const total = end - start + 1;
  const overlapStart = Math.max(start, prevStart);
  const overlapEnd = Math.min(end, prevEnd);
  const overlap = overlapEnd >= overlapStart ? overlapEnd - overlapStart + 1 : 0;
  return total - overlap;
}

/** The column axis overscan clamp (`OVERSCAN_PX` per side, not a full viewport width). Pure. */
export function clampColumnOverscan(
  leftPx: number,
  rightPx: number,
  overscanPx: number,
  canvasWidth: number,
): { leftPx: number; rightPx: number } {
  return {
    leftPx: Math.max(0, leftPx - overscanPx),
    rightPx: Math.min(canvasWidth, rightPx + overscanPx),
  };
}

// WebKit restyles every element when a <style> is removed or a CSSOM rule mutates (~55 ms); an appended
// sheet with text preset, or a custom property on the grid root, restyles only what it touches.
const COLUMN_RULE_CHUNK = 256;
let columnRuleCapacity = 0;

function ensureColumnRules(columnCount: number): void {
  if (columnCount <= columnRuleCapacity) return;
  const next = Math.ceil(columnCount / COLUMN_RULE_CHUNK) * COLUMN_RULE_CHUNK;
  const rules: string[] = [];
  if (columnRuleCapacity === 0) {
    rules.push(
      '.kira-sg .slick-top-panel{height:var(--sg-top-panel-h)}',
      '.kira-sg .slick-preheader-panel{height:var(--sg-preheader-h)}',
      '.kira-sg .slick-topheader-panel{height:var(--sg-topheader-h)}',
      '.kira-sg .slick-headerrow-columns{height:var(--sg-headerrow-h)}',
      '.kira-sg .slick-footerrow-columns{height:var(--sg-footerrow-h)}',
      '.kira-sg .slick-cell{height:var(--sg-cell-h)}',
      '.kira-sg .slick-row{height:var(--sg-row-h)}',
    );
  }
  for (let i = columnRuleCapacity; i < next; i++) {
    rules.push(`.kira-sg .l${i}{left:var(--sg-l${i})}`, `.kira-sg .r${i}{right:var(--sg-r${i})}`);
  }
  const style = document.createElement('style');
  style.textContent = rules.join('\n'); // text before insertion: WebKit's additive path
  document.head.append(style);
  columnRuleCapacity = next;
}

/**
 * `SlickGrid` subclass overriding `getRenderedRange`, the single coupling point to SlickGrid internals. SlickGrid's 3-row runway is smaller than this app's (~20) and not velocity-scaled. Direction comes from the host's velocity sampler (which discards a discrete jump as "at rest"), not protected `vScrollDir`.
 *
 * `setScroller` reparents the scrolling `.slick-header` into the viewport as a sticky strip so header and rows share one scroller; the gutter (column 0, `alwaysRenderColumn`) is a per-row sticky cell.
 *
 * On a `slickgrid` bump, re-check: `render()` calls `getRenderedRange()` returning `{ top, bottom, leftPx, rightPx }`; `setScroller` picks `_headerScrollContainer` and `_viewportScrollContainerY`; measurements use `Utils.height`/`Utils.offset`; `scrollToX` writes `translate3d` on header columns (neutralized in CSS); `_handleScroll`'s 0.8 viewport-width threshold still needs the 20 px override; `alwaysRenderColumn` still exempts a column from horizontal culling.
 */
// `Column<T>`'s `field` is a recursive PathsToStringProps<T> that RowHandle cannot satisfy for arbitrary db column names.
// biome-ignore lint/suspicious/noExplicitAny: see comment above.
export class KiraSlickGrid extends SlickGrid<RowHandle, Column<any>> {
  /** Host-supplied per scroll sample, read fresh per call (runs during SlickGrid's render). Defaults to "at rest". */
  velocity: () => KiraSlickVelocity = () => ({ pxPerFrame: 0, direction: 0 });

  /** Row-axis budget divisor set by the host; a column-virtualizer call inside the row-range computation regressed scroll. */
  mountedColumnCount = 1;

  /** Last *rendered* row bounds, read by the host for `setVisibleWindow`. `onRendered` reports the narrower visible
   * range; pruning to it would defeat decode-cache memoisation for the overscan band. */
  lastRenderedRowBounds: { start: number; end: number } = { start: 0, end: -1 };

  /** Host-supplied performance.now() of the last native `scroll`; a catch-up render never fires while it is recent.
   * Reads tolerate `undefined` on the base constructor's pre-field-init call. */
  lastScrollEventAt: () => number = () => Number.NEGATIVE_INFINITY;

  /** Host-supplied counter of native `scroll` events, read by the chase's per-frame gate (see `scheduleChase`). */
  scrollEventSeq: () => number = () => 0;

  /** `chaseHandle` is the live rAF id (0 when none), `chaseWanted` is recomputed by every `getRenderedRange`.
   * `declare`d: a `= 0` initializer runs after `super()` and would clobber a write made during it; the constructor uses `??=`. */
  declare private chaseHandle: number;
  declare private chaseWanted: boolean;
  /** `scrollEventSeq()` at the previous chase callback, -1 for a chain's first. `declare`d like `chaseHandle`. */
  declare private chaseSeenSeq: number;

  /** Cached average column width: recomputed on a new columns array (`setColumns`) or `onColumnsResized`, since a resize
   * drag mutates `Column.width` in place and the event is the only signal. `declare`d like `chaseHandle`. */
  declare private avgColumnWidthCache: number;
  declare private avgColumnWidthColumns: unknown;
  declare private avgColumnWidthDirty: boolean;

  // `??=`-defaults the `declare`d fields after `super()` so a write made during it survives.
  // biome-ignore lint/suspicious/noExplicitAny: see the class-level comment above.
  constructor(...args: ConstructorParameters<typeof SlickGrid<RowHandle, Column<any>>>) {
    super(...args);
    this.chaseHandle ??= 0;
    this.chaseWanted ??= false;
    this.chaseSeenSeq ??= -1;
    this.avgColumnWidthCache ??= 1;
    this.avgColumnWidthColumns ??= null;
    this.avgColumnWidthDirty ??= true;
    this.onColumnsResized.subscribe(() => {
      this.avgColumnWidthDirty = true;
    });
  }

  /** A catch-up render gates on scroll quiescence, not a frame token (intra-frame order differs between engines).
   *  Terminates: `chaseWanted` clears once a render reaches `target`, which shrinks as the grid goes quiet
   *  (`velocity()` is zero 150 ms after the last sample). The wall-clock gate alone fails (`CHASE_QUIET_MS` 24 ms vs
   *  real p50 32 ms), so a per-frame gate joins it: no native `scroll` between the previous frame and this one. */
  private scheduleChase(): void {
    if (this.chaseHandle) return;
    this.chaseHandle = requestAnimationFrame(() => {
      this.chaseHandle = 0;
      if (!this.chaseWanted) return;
      const tuning = window.__kiraGridTuning;
      const quietMs = tuning?.chaseQuietMsOverride ?? CHASE_QUIET_MS;
      const lastScroll = this.lastScrollEventAt
        ? this.lastScrollEventAt()
        : Number.NEGATIVE_INFINITY;
      const seq = this.scrollEventSeq ? this.scrollEventSeq() : 0;
      const seenSeq = this.chaseSeenSeq ?? -1;
      this.chaseSeenSeq = seq;
      // `chaseQuietMsOverride = 0` disables both gate halves (the contract for the real-Mac A/B and slick-grid.spec.ts T3).
      if (quietMs > 0) {
        // Still scrolling: re-arm; a rAF scheduled from inside a rAF callback lands in a later frame.
        if (performance.now() - lastScroll < quietMs) {
          this.scheduleChase();
          return;
        }
        // Per-frame half. `seenSeq === -1` is a chain's first callback: nothing to compare, so re-arm rather than guess.
        if ((tuning?.chaseFrameGateOverride ?? true) && seq !== seenSeq) {
          this.scheduleChase();
          return;
        }
      }
      this.render();
    });
  }

  // Upstream mutates one <style> per grid; see `ensureColumnRules`. `rtl` keeps upstream's sheet (no call site sets it).
  protected override createCssRules(): void {
    if (this._options.rtl) {
      super.createCssRules();
      return;
    }
    ensureColumnRules(this.columns.length);
    const o = this._options;
    const box = this._container;
    box.classList.add('kira-sg');
    // Column 0 is the sticky gutter (`alwaysRenderColumn`, gridHostShared.ts).
    const gutter = this.columns[0]?.alwaysRenderColumn ? this.columns[0] : undefined;
    box.classList.toggle('kira-sticky-gutter', gutter !== undefined);
    box.style.setProperty('--sg-gutter-w', `${gutter?.width ?? 0}px`);
    box.style.setProperty('--sg-top-panel-h', `${o.topPanelHeight}px`);
    box.style.setProperty('--sg-preheader-h', `${o.preHeaderPanelHeight}px`);
    box.style.setProperty('--sg-topheader-h', `${o.topHeaderPanelHeight}px`);
    box.style.setProperty('--sg-headerrow-h', `${o.headerRowHeight}px`);
    box.style.setProperty('--sg-footerrow-h', `${o.footerRowHeight}px`);
    box.style.setProperty('--sg-row-h', `${o.rowHeight}px`);
    box.style.setProperty(
      '--sg-cell-h',
      o.enableVariableRowHeight
        ? `calc(100% - ${this.cellHeightDiff}px)`
        : `${(o.rowHeight ?? 0) - this.cellHeightDiff}px`,
    );
  }

  protected override removeCssRules(): void {
    if (this._options.rtl) super.removeCssRules();
  }

  /** `declare`d: runs inside `super()`. */
  declare private shimmedViewport: HTMLDivElement | null;

  protected override setScroller(): void {
    super.setScroller();
    if (this._options.rtl) return;
    const header = this._headerScrollContainer;
    const viewport = this._viewportScrollContainerY;
    if (header.parentElement !== viewport) viewport.prepend(header);
    header.classList.add('kira-sticky-header');
    viewport.classList.add('kira-scroll-viewport');
    viewport.parentElement?.classList.add('kira-scroll-pane');
    if (this.shimmedViewport === viewport) return;
    Object.defineProperty(viewport, 'getBoundingClientRect', {
      configurable: true,
      value: (): DOMRect => {
        const r = Element.prototype.getBoundingClientRect.call(viewport);
        const inset = Math.min(header.offsetHeight, r.height);
        return new DOMRect(r.x, r.y + inset, r.width, r.height - inset);
      },
    });
    this.shimmedViewport = viewport;
  }

  protected override applyColumnWidths(): void {
    if (this._options.rtl) {
      super.applyColumnWidths();
      return;
    }
    const style = this._container.style;
    style.setProperty('--sg-scroll-canvas-w', `${this.canvasWidth}px`);
    for (let i = 0; i < this.columns.length; i++) {
      const column = this.columns[i];
      if (!column) continue;
      const x = this.columnPosLeft[i] ?? 0;
      const w = column.hidden ? 0 : column.width || 0;
      style.setProperty(`--sg-l${i}`, `${x}px`);
      style.setProperty(`--sg-r${i}`, `${this.canvasWidth - x - w}px`);
    }
  }

  /** The sticky gutter hides the leftmost gutter-width px, so the visible data band is narrower than stock assumes. */
  protected override internalScrollColumnIntoView(left: number, right: number): void {
    if (!this._container.classList.contains('kira-sticky-gutter')) {
      super.internalScrollColumnIntoView(left, right);
      return;
    }
    const gutterWidth = this.columns[0]?.width ?? 0;
    if (right <= gutterWidth) return; // the gutter itself never scrolls out of view
    const viewport = this._viewportScrollContainerX;
    const dataLeft = left - gutterWidth;
    const dataRight = right - gutterWidth;
    const band = viewport.clientWidth - gutterWidth;
    if (dataLeft < this.scrollLeft) {
      viewport.scrollLeft = Math.max(0, dataLeft);
      this.handleScroll();
      this.render();
    } else if (dataRight > this.scrollLeft + band) {
      viewport.scrollLeft = Math.max(0, Math.min(dataLeft, dataRight - band));
      this.handleScroll();
      this.render();
    }
  }

  /** v6 reads the active row from `data-row`, which the host rewrites to the page row (differs under a search filter).
   * Restore the display position for the call so `activeRow`, the `active` class and the change event see it. */
  protected override setActiveCellInternal(
    newCell: HTMLDivElement | null,
    opt_editMode?: boolean | null,
    preClickModeOn?: boolean | null,
    suppressActiveCellChangedEvent?: boolean,
    e?: Event | SlickEvent,
  ): void {
    const rowEl = newCell?.closest<HTMLElement>('.slick-row') ?? null;
    const pageRow = rowEl?.dataset.row;
    const displayRow = rowEl ? this.getRowFromNode(rowEl) : null;
    if (rowEl && pageRow !== undefined && displayRow !== null)
      rowEl.dataset.row = String(displayRow);
    try {
      super.setActiveCellInternal(
        newCell,
        opt_editMode,
        preClickModeOn,
        suppressActiveCellChangedEvent,
        e,
      );
    } finally {
      if (rowEl && pageRow !== undefined) rowEl.dataset.row = pageRow;
    }
  }

  /** `slickgrid` renders horizontally only after 0.8 viewport widths of scroll (it assumes a full-viewport buffer per side);
   * this grid clamps the buffer to `OVERSCAN_PX`, so render from 20 px on the same coalesced rAF path. */
  protected override _handleScroll(eventType?: 'mousewheel' | 'scroll' | 'system'): boolean {
    const moved = super._handleScroll(eventType);
    if (moved && Math.abs(this.scrollLeft - this.lastRenderedScrollLeft) > 20) {
      this.enqueueSingleViewportRender();
    }
    return moved;
  }

  /** A catch-up render pending at unmount would re-enter `render()` against a torn-down grid; cancel it first. */
  override destroy(shouldDestroyAllElements?: boolean): void {
    if (this.shimmedViewport) Reflect.deleteProperty(this.shimmedViewport, 'getBoundingClientRect');
    this.shimmedViewport = null;
    if (this.chaseHandle) cancelAnimationFrame(this.chaseHandle);
    this.chaseHandle = 0;
    this.chaseWanted = false;
    this.chaseSeenSeq = -1;
    super.destroy(shouldDestroyAllElements);
  }

  override getRenderedRange(
    viewportTop?: number,
    viewportLeft?: number,
  ): { top: number; bottom: number; leftPx: number; rightPx: number } {
    // `SlickGrid`'s constructor calls `init()`, which renders and calls this before subclass field initialisers run:
    // `velocity`, `mountedColumnCount`, `chaseWanted` and `lastRenderedRowBounds` are `undefined` then; reads tolerate it.
    const range = super.getVisibleRange(viewportTop, viewportLeft);
    const { pxPerFrame, direction } = this.velocity
      ? this.velocity()
      : { pxPerFrame: 0, direction: 0 as const };
    // Reported here because `render()` is the only shipped caller of `getRenderedRange()`, so it stays 1:1 with a render.
    scrollTrace.noteRunwayVelocity(pxPerFrame);
    const dataLength = this.getDataLength();
    const rowHeight = this.getOptions().rowHeight ?? 28;

    // The strictly visible range is always returned in full: nothing on screen is deferred.
    const mustStart = Math.max(0, range.top);
    const mustEnd = Math.min(range.bottom, dataLength - 1);

    const target = rowRangeBounds(
      { startIndex: range.top, endIndex: range.bottom, count: dataLength },
      rowHeight,
      pxPerFrame,
      direction,
      this.mountedColumnCount || 1,
      {
        baseLeadPx: BASE_LEAD_PX,
        baseTrailPx: BASE_TRAIL_PX,
        leadFrames: LEAD_FRAMES,
        maxLeadPx: MAX_LEAD_PX,
        cellBudget: CELL_BUDGET,
      },
    );

    // The previous returned range proxies SlickGrid's `rowsCache` (`cleanupRows` keeps exactly it; `enableCellRowSpan` is off).
    const prev = this.lastRenderedRowBounds ?? { start: 0, end: -1 };

    const mustNewRows = countNewRows(mustStart, mustEnd, prev.start, prev.end);

    // Per-call budget in rows: MAX_NEW_CELLS_PER_RENDER over the mounted column count (as `rowRangeBounds`' CELL_BUDGET).
    const budgetRows = Math.floor(
      MAX_NEW_CELLS_PER_RENDER / Math.max(1, this.mountedColumnCount || 1),
    );

    let start: number;
    let end: number;
    if (mustEnd < mustStart) {
      // No data or nothing visible.
      start = 0;
      end = -1;
    } else if (mustNewRows >= budgetRows) {
      // Even the floor is expensive: accept a viewport-bounded cost and defer all runway to the chase.
      start = mustStart;
      end = mustEnd;
    } else {
      // Expand from `must` toward `target`, lead side first, until `target` or the budget runs out; a row inside `prev` is free.
      // The runway part is also capped by MAX_NEW_LEAD_CELLS_PER_RENDER (a no-op while equal to MAX_NEW_CELLS_PER_RENDER).
      const leadBudgetRows = Math.floor(
        MAX_NEW_LEAD_CELLS_PER_RENDER / Math.max(1, this.mountedColumnCount || 1),
      );
      let remaining = Math.min(budgetRows - mustNewRows, leadBudgetRows);
      start = mustStart;
      end = mustEnd;
      const growEnd = (limit: number) => {
        while (end < limit) {
          const next = end + 1;
          if (next < prev.start || next > prev.end) {
            if (remaining <= 0) break;
            remaining -= 1;
          }
          end = next;
        }
      };
      const growStart = (limit: number) => {
        while (start > limit) {
          const next = start - 1;
          if (next < prev.start || next > prev.end) {
            if (remaining <= 0) break;
            remaining -= 1;
          }
          start = next;
        }
      };
      // Backward (direction < 0) leads on the start side, else the end side, matching `rowRangeBounds`.
      if (direction < 0) {
        growStart(target.start);
        growEnd(target.end);
      } else {
        growEnd(target.end);
        growStart(target.start);
      }
    }

    // A range narrower than `target` wants a catch-up render; both are recomputed per call, so no queue of stale ranges.
    this.chaseWanted = end >= start && (start > target.start || end < target.end);
    if (this.chaseWanted) this.scheduleChase();

    // Read as `prev` on the next call.
    this.lastRenderedRowBounds = { start, end };
    const { leftPx, rightPx } = clampColumnOverscan(
      range.leftPx,
      range.rightPx,
      OVERSCAN_PX,
      this.canvasWidth,
    );
    // Row budget's column divisor, approximated from this render's column window and average width (one frame stale):
    // SlickGrid has no separate column virtualizer, and calling one inside the row-range computation regressed scroll.
    const columns = this.getColumns() ?? [];
    if (this.avgColumnWidthDirty || this.avgColumnWidthColumns !== columns) {
      const totalWidth = columns.reduce((sum, c) => sum + (c.width ?? 0), 0) || 1;
      this.avgColumnWidthCache = totalWidth / Math.max(1, columns.length);
      this.avgColumnWidthColumns = columns;
      this.avgColumnWidthDirty = false;
    }
    this.mountedColumnCount = Math.max(1, Math.ceil((rightPx - leftPx) / this.avgColumnWidthCache));
    return { top: start, bottom: end, leftPx, rightPx };
  }

  /** Renders for the viewport's current scroll offsets after a direct `scrollTop`/`scrollLeft` write, before the event lands. */
  syncToViewportScroll(): void {
    this.handleScroll();
    this.render();
  }

  /** `render()` is synchronous, so report its duration to `scrollTrace.noteRenderMs` instead of approximating via `nextTick`.
   * Chase logic runs inside `super.render()`, so the timing covers chase-scheduled catch-ups too. */
  override render(): void {
    const start = performance.now();
    window.__kiraGridScrollWorkStart?.(start);
    super.render();
    scrollTrace.noteRenderMs(performance.now() - start);
  }
}
