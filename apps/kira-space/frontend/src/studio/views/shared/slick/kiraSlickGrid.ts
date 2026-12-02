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

// A views/<kind>/* file may not import another views/<kind>/*, and views/console/
// ConsoleSlickGrid.vue needs this class and its scroll mechanism unmodified.

// main.ts's `declare global` is the source of truth; this program (tests/unit/tsconfig.json) needs
// its own copy, as tests/ui/global.d.ts has.
declare global {
  interface Window {
    __kiraGridScrollWorkStart?: (t: number) => void;
    __kiraGridTuning?: {
      /** Overrides columns.ts's CHASE_QUIET_MS; read fresh per chase callback. 0 restores "fire on
       *  the very next rAF, unconditionally", so a real-Mac A/B (docs/PERF.md) is a console line. */
      chaseQuietMsOverride?: number;
      /** `false` drops the chase's per-frame gate, leaving the CHASE_QUIET_MS wall-clock one (see
       *  `scheduleChase`). `chaseQuietMsOverride = 0` still disables both. */
      chaseFrameGateOverride?: boolean;
      /** Read by SlickGridHost.vue's velocity sampler, not this file; declared here because
       *  declaration merging needs an identical shape to main.ts. */
      freshVelocitySampleOverride?: boolean;
    };
  }
}

export interface KiraSlickVelocity {
  pxPerFrame: number;
  direction: 1 | -1 | 0;
}

/** How many rows in `[start, end]` fall outside `[prevStart, prevEnd]`, i.e. are not already in
 *  SlickGrid's `rowsCache` (`prev` is `lastRenderedRowBounds`; `cleanupRows` keeps exactly the
 *  previously returned range). Pure, so the batch-cap arithmetic is testable without a `SlickGrid`. */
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

/** The column axis's overscan clamp (`OVERSCAN_PX` per side, not a full viewport width). Pure, so
 *  it is testable without a live DOM container. */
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

// WebKit rebuilds every element's style when a <style> is removed or a CSSOM rule is mutated
// (~55 ms on the test page); a sheet appended with its text already set, or a custom property on
// the grid root, restyles only what it touches. So column rules live in one append-only sheet and
// per-grid values live on the grid root.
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
 * A thin `SlickGrid` subclass overriding `getRenderedRange`, the single coupling point to SlickGrid
 * internals. SlickGrid's runway is smaller than this app's at rest (3 rows/side `minRowBuffer`
 * against 560px, about 20 rows/side) and not velocity-scaled in motion; adopting it would worsen
 * fast-scroll. This reuses `rowRangeBounds` (columns.ts); `tests/unit/row-range-bounds.spec.ts`
 * covers that arithmetic, kira-slick-grid.spec.ts the column-overscan clamp and `countNewRows`.
 *
 * Every SlickGrid method called here is public in the `.d.ts`: `getVisibleRange`, `getDataLength`,
 * `getOptions`, `getCanvasNode`. `vScrollDir` (protected) is never read: direction comes from the
 * host's velocity sampler (`velocity`), which discards a discrete jump as "at rest"
 * (`MAX_PLAUSIBLE_ROW_VELOCITY_PX_PER_FRAME`), a case a sign test on `vScrollDir` would not.
 * **On a `slickgrid` version bump, re-check that `render()` still calls `this.getRenderedRange()`
 * and that it returns `{ top, bottom, leftPx, rightPx }`.**
 *
 * `setScroller` reparents the scrolling `.slick-header` into the scroll viewport as a sticky strip,
 * so header and rows share one native scroller. The gutter (column 0, `alwaysRenderColumn`) is a
 * per-row `position: sticky` cell (slickTheme.css). `getBoundingClientRect` on the viewport reports
 * only the rows band, the box SlickGrid's `Utils.height`/`Utils.offset` assume.
 *
 * Re-check on a `slickgrid` bump: `setScroller` still picks `_headerScrollContainer` and
 * `_viewportScrollContainerY`; viewport measurements still go through `Utils.height`/`Utils.offset`;
 * `scrollToX` still writes `translate3d` on the header columns (neutralized in CSS, never per
 * scroll); `_handleScroll`'s horizontal render threshold (0.8 viewport width) still needs the 20 px
 * override below; `alwaysRenderColumn` still exempts a column from horizontal cell culling.
 */
// `Column<T>`'s `field` is a recursive PathsToStringProps<T> that RowHandle cannot satisfy for
// arbitrary db column names; widened to `any`.
// biome-ignore lint/suspicious/noExplicitAny: see comment above.
export class KiraSlickGrid extends SlickGrid<RowHandle, Column<any>> {
  /** Supplied by the host on every scroll sample; read fresh per call (runs during SlickGrid's
   *  render), never memoised. Defaults to "at rest" so an unwired grid renders the baseline runway. */
  velocity: () => KiraSlickVelocity = () => ({ pxPerFrame: 0, direction: 0 });

  /** Row-axis budget divisor, updated by the host from `onRendered`. Calling into a column
   *  virtualizer from inside the row-range computation measurably regressed the scroll budget. */
  mountedColumnCount = 1;

  /** The last `{start, end}` *rendered* row bounds, read by the host's `onRendered` handler for the
   *  page-row window it hands `setVisibleWindow`. SlickGrid's `onRendered` reports the narrower
   *  *visible* range; pruning to it would defeat decode-cache memoisation for the overscan band. */
  lastRenderedRowBounds: { start: number; end: number } = { start: 0, end: -1 };

  /** Supplied by the host: performance.now() at the last native `scroll` event. The gate: a
   *  catch-up render never fires while this is recent. Defaults to "never scrolled". Like the other
   *  host-supplied fields, reads tolerate `undefined` on the base constructor's pre-field-init call. */
  lastScrollEventAt: () => number = () => Number.NEGATIVE_INFINITY;

  /** Supplied by the host: a counter incremented by every native `scroll` event. The chase's
   *  per-frame gate reads it (see `scheduleChase`). Reads tolerate `undefined` pre-field-init. */
  scrollEventSeq: () => number = () => 0;

  /** `chaseHandle` is the live `requestAnimationFrame` id (0 when none); `chaseWanted` is
   *  recomputed by every `getRenderedRange` and read by the chase callback, so a call landing after
   *  the deficit closed is a cheap no-op (see `scheduleChase`). Reads tolerate `undefined` on the
   *  first, pre-field-init call.
   *
   *  `declare`d because a plain `= 0` initializer runs after `super()` returns and would clobber a
   *  write made during `super()` (via `init()` -> `resizeCanvas()` -> `render()`), losing an armed
   *  rAF id as `ancestorScrollHandler` lost its listener. Currently unreachable (`chaseWanted` is
   *  false on that first call), but defended regardless. The constructor nullish-assigns defaults
   *  with `??=`, never `=`, so it cannot clobber a genuine early write. */
  declare private chaseHandle: number;
  declare private chaseWanted: boolean;
  /** `scrollEventSeq()` as of the previous chase callback, or -1 for the first callback of a chain.
   *  `declare`d like `chaseHandle`. */
  declare private chaseSeenSeq: number;

  /** Average column width divisor for `getRenderedRange`, cached: recomputed when the columns array
   *  is a new reference (`setColumns`) or `onColumnsResized` fires (a drag mutates each
   *  `Column.width` in place, so the event is the only signal). `declare`d like `chaseHandle`. */
  declare private avgColumnWidthCache: number;
  declare private avgColumnWidthColumns: unknown;
  declare private avgColumnWidthDirty: boolean;

  // Forwards to `SlickGrid`'s constructor, then `??=`-defaults the `declare`d fields so a write made
  // during `super()` survives.
  // biome-ignore lint/suspicious/noExplicitAny: see the class-level comment above.
  constructor(...args: ConstructorParameters<typeof SlickGrid<RowHandle, Column<any>>>) {
    super(...args);
    this.chaseHandle ??= 0;
    this.chaseWanted ??= false;
    this.chaseSeenSeq ??= -1;
    this.avgColumnWidthCache ??= 1;
    this.avgColumnWidthColumns ??= null;
    this.avgColumnWidthDirty ??= true;
    // A resize drag mutates `Column.width` in place; this event is the only signal the cached
    // average needs recomputing.
    this.onColumnsResized.subscribe(() => {
      this.avgColumnWidthDirty = true;
    });
  }

  /** A catch-up render is gated on scroll *quiescence*, not a frame token ("did a render already run
   *  this frame?"): the intra-frame order of the scroll-driven render and a same-frame chase differs
   *  between engines and input paths, so a fix depending on it is right in one environment and
   *  wrong in another. "Is a scroll still live?" holds in every frame that carries a scroll-driven
   *  render. Termination: `chaseWanted` clears once a render reaches `target`, and `target`
   *  shrinks as the grid goes quiet (the host's `velocity()` reports zero 150 ms after the last
   *  sample), so the loop cannot spin forever.
   *
   *  The wall-clock half is not sufficient alone. `CHASE_QUIET_MS` is 24 ms, but real hardware
   *  reports a p50 frame duration of 32.1 ms (docs/PERF.md §2.1c) and the wheel-fling harness p50
   *  29 / p95 58 / max 65 ms. When a frame outlasts the threshold, "24 ms since the last scroll
   *  event" stops meaning "no scroll drives this frame" (the event was in the previous, long frame)
   *  and the gate opens on a frame carrying a scroll-driven render: 7-9 doubled frames out of ~80.
   *
   *  So a per-frame gate joins it: a catch-up render requires that no native `scroll` event
   *  arrived between the previous animation frame and this one, read as a sequence number, not a
   *  duration. It stays ordering-agnostic. After a fling stops, the chase converges from the second
   *  quiet frame rather than the first. */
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
      // `chaseQuietMsOverride = 0` disables both gate halves ("fire on the very next rAF", the
      // documented contract for the real-Mac A/B and slick-grid.spec.ts T3).
      if (quietMs > 0) {
        // Still scrolling: this frame has a scroll-driven render. Re-arm; a rAF scheduled from
        // inside a rAF callback lands in a later frame.
        if (performance.now() - lastScroll < quietMs) {
          this.scheduleChase();
          return;
        }
        // Per-frame half. `seenSeq === -1` is the first callback of a chain: nothing to compare, so
        // re-arm rather than guess.
        if ((tuning?.chaseFrameGateOverride ?? true) && seq !== seenSeq) {
          this.scheduleChase();
          return;
        }
      }
      this.render();
    });
  }

  // Upstream keeps one <style> per grid and mutates its rules; see `ensureColumnRules`. `rtl` keeps
  // upstream's sheet (no call site sets it).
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

  /** The sticky gutter hides the leftmost gutter-width px of the viewport, so the visible data band
   *  is that much narrower than stock assumes. */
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

  /** v6 reads the active row from the row node's `data-row`, which the host rewrites to the page row
   *  (differs from the display position under a search filter). Restore the display position for
   *  the call so `activeRow`, the `active` class and the change event all see it. */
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

  /** `slickgrid` renders horizontally only once the scroll moved 0.8 viewport widths, which assumes
   *  its own full-viewport cell buffer per side. This grid clamps that buffer to `OVERSCAN_PX`, so
   *  render from 20 px (the v5 trigger) on the same coalesced rAF path. */
  protected override _handleScroll(eventType?: 'mousewheel' | 'scroll' | 'system'): boolean {
    const moved = super._handleScroll(eventType);
    if (moved && Math.abs(this.scrollLeft - this.lastRenderedScrollLeft) > 20) {
      this.enqueueSingleViewportRender();
    }
    return moved;
  }

  /** A catch-up render armed by `getRenderedRange` and still pending when the host unmounts would
   *  re-enter `render()` against a torn-down grid; cancel it before the real teardown. */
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
    // Defensive reads: `SlickGrid`'s constructor calls `init()`, which renders synchronously and so
    // calls this override before a subclass's field initialisers run. `this.velocity`,
    // `this.mountedColumnCount`, `this.chaseWanted` and `this.lastRenderedRowBounds` are `undefined`
    // on that call (`TypeError: this.velocity is not a function` otherwise); every read tolerates it.
    const range = super.getVisibleRange(viewportTop, viewportLeft);
    const { pxPerFrame, direction } = this.velocity
      ? this.velocity()
      : { pxPerFrame: 0, direction: 0 as const };
    // Report the runway's velocity input here, where the number exists; `render()` is the only
    // caller of this override in the shipped configuration (the other `getRenderedRange()` call
    // sites are the RowDetailView/grouping plugins, unregistered), so it stays 1:1 with a render.
    scrollTrace.noteRunwayVelocity(pxPerFrame);
    const dataLength = this.getDataLength();
    const rowHeight = this.getOptions().rowHeight ?? 28;

    // 1. The strictly visible range, always returned in full: nothing on screen is deferred.
    const mustStart = Math.max(0, range.top);
    const mustEnd = Math.min(range.bottom, dataLength - 1);

    // 2. The full target (visible + velocity-scaled runway) with no per-call budget.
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

    // 3. The previous returned range, a proxy for SlickGrid's `rowsCache` (`cleanupRows` keeps
    // exactly it; `enableCellRowSpan` is off).
    const prev = this.lastRenderedRowBounds ?? { start: 0, end: -1 };

    // 4. Rows the non-negotiable floor alone must build fresh this call.
    const mustNewRows = countNewRows(mustStart, mustEnd, prev.start, prev.end);

    // 5. Per-call budget in rows: MAX_NEW_CELLS_PER_RENDER over the mounted column count (as
    // `rowRangeBounds`' CELL_BUDGET).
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
      // 6. Even the floor is expensive: accept a viewport-bounded cost and defer all runway to the
      // chase.
      start = mustStart;
      end = mustEnd;
    } else {
      // 7. Expand outward from `must` toward `target`, lead side first (`rowRangeBounds`' direction
      // bias), until `target` or the budget runs out. A row already inside `prev` is free; only a
      // new row spends budget. The runway portion is also capped by MAX_NEW_LEAD_CELLS_PER_RENDER
      // (equal to MAX_NEW_CELLS_PER_RENDER, so a no-op until lowered); `budgetRows` stays the
      // absolute ceiling and step 6's floor short-circuit.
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
      // direction < 0 (backward) leads on the start side, direction >= 0 on the end side, as
      // `rowRangeBounds` assigns [leadRows, trailRows] / [trailRows, leadRows].
      if (direction < 0) {
        growStart(target.start);
        growEnd(target.end);
      } else {
        growEnd(target.end);
        growStart(target.start);
      }
    }

    // 8. A range narrower than `target` on either side wants a catch-up render. Every call
    // recomputes `must`/`target` from the current scroll position, so there is no queue of stale
    // ranges. `chaseWanted` is recomputed per call, so a call after the deficit closed clears it;
    // `scheduleChase()` decides when a wanted chase may render.
    this.chaseWanted = end >= start && (start > target.start || end < target.end);
    if (this.chaseWanted) this.scheduleChase();

    // 9. The returned range, read by step 3 on the next call.
    this.lastRenderedRowBounds = { start, end };
    const { leftPx, rightPx } = clampColumnOverscan(
      range.leftPx,
      range.rightPx,
      OVERSCAN_PX,
      this.canvasWidth,
    );
    // The row budget's column divisor, self-maintained: SlickGrid has no separate column
    // virtualizer to call into (calling one from inside the row-range computation regressed the
    // scroll budget). Approximated locally from this render's column window and the average column
    // width. One frame stale by construction: set for the next call from this call's leftPx/rightPx.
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

  /** Re-reads the viewport's scroll offsets and renders for them: after a caller set
   *  `scrollTop`/`scrollLeft` directly (restoring a saved position), before the scroll event lands. */
  syncToViewportScroll(): void {
    this.handleScroll();
    this.render();
  }

  /** `render()` is fully synchronous, so the duration is in hand; report it to
   *  `scrollTrace.noteRenderMs` instead of approximating via a Vue `nextTick` (no Vue patch on this
   *  path). Also the seam: batch-capping and chase logic live in `getRenderedRange`, called inside
   *  `super.render()`, so timing wraps chase-scheduled catch-ups too. */
  override render(): void {
    const start = performance.now();
    window.__kiraGridScrollWorkStart?.(start);
    super.render();
    scrollTrace.noteRenderMs(performance.now() - start);
  }
}
