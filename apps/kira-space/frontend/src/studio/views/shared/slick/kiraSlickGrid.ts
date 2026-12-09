import { useDebounceFn } from '@vueuse/core';
import { TIMING } from '@workbench/behaviour/timing';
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

// Shared because a views/<kind>/* file may not import another, and ConsoleSlickGrid.vue needs this
// class unmodified.

// main.ts's `declare global` is the source of truth; the unit-test program needs a copy.
declare global {
  interface Window {
    __kiraGridScrollWorkStart?: (t: number) => void;
    __kiraGridTuning?: {
      /**
       * Overrides CHASE_QUIET_MS per chase callback; 0 fires on the next rAF (real-Mac A/B,
       * docs/PERF.md).
       */
      chaseQuietMsOverride?: number;
      /**
       * `false` drops the per-frame gate, leaving the wall-clock one; `chaseQuietMsOverride = 0`
       * disables both.
       */
      chaseFrameGateOverride?: boolean;
      /**
       * Read by SlickGridHost.vue's velocity sampler; declared here because declaration merging
       * needs main.ts's shape.
       */
      freshVelocitySampleOverride?: boolean;
    };
  }
}

export interface KiraSlickVelocity {
  pxPerFrame: number;
  direction: 1 | -1 | 0;
}

/**
 * Rows in `[start, end]` outside `[prevStart, prevEnd]`: the span `cleanupRows` keeps in
 * `rowsCache`.
 */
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

/** Column axis overscan clamp (`OVERSCAN_PX` per side, not a full viewport width). Pure. */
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

// WebKit restyles every element when a <style> is removed or a CSSOM rule mutates (~55 ms); an
// appended sheet or a root custom property restyles only what it touches.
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
 * `SlickGrid` subclass overriding `getRenderedRange`, the one coupling point to SlickGrid
 * internals: its 3-row runway is smaller than this app's (~20) and not velocity-scaled.
 * `setScroller` reparents the scrolling `.slick-header` into the viewport as a sticky strip; the
 * gutter (`alwaysRenderColumn`) is `absolute`, pinned by an inline `translateX` per mounted gutter
 * cell (`pinGutter`, `placeGutterCells`): an inherited container var restyled the whole grid per
 * scroll event. It is per-row `position: sticky` only while a sideways scroll runs. On a
 * `slickgrid` bump re-check: `rowsCache[*].cellNodesByColumnIdx[0]` (after
 * `ensureCellNodesInRowsCache`) is the gutter node, `getRenderedRange()` returning
 * `{ top, bottom, leftPx, rightPx }`, `_headerScrollContainer`,
 * `_viewportScrollContainerY`, `Utils.height`/`Utils.offset`, `scrollToX`'s `translate3d`
 * (neutralized in CSS), `_handleScroll`'s 0.8 threshold, `alwaysRenderColumn` culling, and that no
 * per-row `position: sticky` cell composites every row.
 */
// `Column<T>`'s `field` recursion cannot fit db column names.
// biome-ignore lint/suspicious/noExplicitAny: see comment above.
export class KiraSlickGrid extends SlickGrid<RowHandle, Column<any>> {
  /** Host-supplied per scroll sample, read fresh per call during render. Defaults to "at rest". */
  velocity: () => KiraSlickVelocity = () => ({ pxPerFrame: 0, direction: 0 });

  /**
   * Row-axis budget divisor set by the host; a column-virtualizer call inside the row-range
   * computation regressed scroll.
   */
  mountedColumnCount = 1;

  /**
   * Last *rendered* row bounds for `setVisibleWindow`: `onRendered` reports the narrower visible
   * range, and pruning to it would defeat decode-cache memoisation for the overscan band.
   */
  lastRenderedRowBounds: { start: number; end: number } = { start: 0, end: -1 };

  /**
   * Host-supplied performance.now() of the last native `scroll`; a catch-up render never fires
   * while it is recent. Reads tolerate `undefined` before field init.
   */
  lastScrollEventAt: () => number = () => Number.NEGATIVE_INFINITY;

  /** Host-supplied native `scroll` counter, read by the chase's per-frame gate. */
  scrollEventSeq: () => number = () => 0;

  /**
   * `chaseHandle` is the live rAF id (0 when none), `chaseWanted` is recomputed per
   * `getRenderedRange`. `declare`d: a `= 0` initializer after `super()` would clobber an earlier
   * write.
   */
  declare private chaseHandle: number;
  declare private chaseWanted: boolean;
  /**
   * `scrollEventSeq()` at the previous chase callback, -1 for a chain's first. `declare`d like
   * `chaseHandle`.
   */
  declare private chaseSeenSeq: number;

  /** Last `scrollLeft` applied to mounted gutter cells; `declare`d like `chaseHandle`. */
  declare private gutterX: number | undefined;
  /** True from a horizontal-dominant scroll until `unstickGutter` fires; `declare`d likewise. */
  declare private gutterSticky: boolean | undefined;
  declare private unstickGutter: ReturnType<typeof useDebounceFn> | undefined;

  /**
   * Cached average column width: recomputed on new columns or `onColumnsResized`, since a resize
   * drag mutates `Column.width` in place. `declare`d like `chaseHandle`.
   */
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

  /**
   * A catch-up render gates on scroll quiescence, not a frame token (intra-frame order differs per
   * engine). It ends when `chaseWanted` clears at `target`, which shrinks as the grid quiets. The
   * wall-clock gate alone fails (24 ms vs real p50 32 ms), so a per-frame gate joins it.
   */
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
      // `chaseQuietMsOverride = 0` disables both gate halves (real-Mac A/B and slick-grid.spec.ts
      // T3).
      if (quietMs > 0) {
        // Still scrolling: re-arm; a rAF scheduled inside a rAF callback lands in a later frame.
        if (performance.now() - lastScroll < quietMs) {
          this.scheduleChase();
          return;
        }
        // Per-frame half. `seenSeq === -1` is a chain's first callback: nothing to compare, so
        // re-arm.
        if ((tuning?.chaseFrameGateOverride ?? true) && seq !== seenSeq) {
          this.scheduleChase();
          return;
        }
      }
      this.render();
    });
  }

  // Upstream mutates one <style> per grid; see `ensureColumnRules`. `rtl` keeps upstream's sheet
  // (no caller sets it).
  protected override createCssRules(): void {
    if (this._options.rtl) {
      super.createCssRules();
      return;
    }
    ensureColumnRules(this.columns.length);
    const o = this._options;
    const box = this._container;
    box.classList.add('kira-sg');
    const gutter = this.columns[0]?.alwaysRenderColumn ? this.columns[0] : undefined;
    box.classList.toggle('kira-pinned-gutter', gutter !== undefined);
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

  /**
   * The pinned gutter hides the leftmost gutter-width px, so the visible data band is narrower than
   * stock assumes.
   */
  protected override internalScrollColumnIntoView(left: number, right: number): void {
    if (!this._container.classList.contains('kira-pinned-gutter')) {
      super.internalScrollColumnIntoView(left, right);
      return;
    }
    const gutterWidth = this.columns[0]?.width ?? 0;
    if (right <= gutterWidth) return; // the gutter never scrolls out of view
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

  /**
   * v6 reads the active row from `data-row`, which the host rewrites to the page row: restore the
   * display position so `activeRow`, the `active` class and the change event agree.
   */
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

  /**
   * `slickgrid` renders horizontally only after 0.8 viewport widths of scroll; this grid clamps the
   * buffer to `OVERSCAN_PX`, so render from 20 px on the same rAF path.
   */
  protected override _handleScroll(eventType?: 'mousewheel' | 'scroll' | 'system'): boolean {
    const dx = Math.abs(this.scrollLeft - this.prevScrollLeft);
    const dy = Math.abs(this.scrollTop - this.prevScrollTop);
    const moved = super._handleScroll(eventType);
    this.pinGutter(dx > dy);
    if (moved && Math.abs(this.scrollLeft - this.lastRenderedScrollLeft) > 20) {
      this.enqueueSingleViewportRender();
    }
    return moved;
  }

  /**
   * Gutter follows `scrollLeft` through an inline `translateX` on each mounted gutter cell; a
   * horizontal-dominant scroll instead adds `kira-gutter-sticky` (native pin, no one-frame lag)
   * until `TIMING.gutterUnstick` after the last such event, with no writes while sticky. Vertical
   * scroll never touches layers.
   */
  private pinGutter(horizontal: boolean): void {
    const box = this._container;
    if (this._options.rtl || !box.classList.contains('kira-pinned-gutter')) return;
    if (!horizontal) {
      if (!this.gutterSticky && this.scrollLeft !== this.gutterX) {
        this.placeGutterCells(this.scrollLeft);
      }
      return;
    }
    if (!this.gutterSticky) {
      this.gutterSticky = true;
      // Inline `translateX` would beat the sticky rule's `transform: none`.
      this.placeGutterCells(null);
      box.classList.add('kira-gutter-sticky');
    }
    // `useDebounceFn` has no `cancel` here: a timer pending at `destroy` finds `_container` nulled.
    this.unstickGutter ??= useDebounceFn(() => {
      const el = this._container;
      if (!el) return;
      // Pin before unpin, in one task: no frame shows the gutter at x=0.
      this.gutterSticky = false;
      this.placeGutterCells(this.scrollLeft);
      el.classList.remove('kira-gutter-sticky');
    }, TIMING.gutterUnstick);
    void this.unstickGutter();
  }

  /** Inline `translateX` on every mounted row's gutter cell (column 0); null or 0 clears it. */
  private placeGutterCells(x: number | null): void {
    const value = x ? `translateX(${x}px)` : '';
    for (const key in this.rowsCache) {
      // `cellNodesByColumnIdx` fills lazily: a freshly built row's gutter node is not in it yet.
      this.ensureCellNodesInRowsCache(Number(key));
      const cell = this.rowsCache[key]?.cellNodesByColumnIdx[0];
      if (cell && cell.style.transform !== value) cell.style.transform = value;
    }
    this.gutterX = x ?? undefined;
  }

  /** A catch-up render pending at unmount would re-enter `render()` against a torn-down grid. */
  override destroy(shouldDestroyAllElements?: boolean): void {
    if (this.shimmedViewport) Reflect.deleteProperty(this.shimmedViewport, 'getBoundingClientRect');
    this.shimmedViewport = null;
    if (this.chaseHandle) cancelAnimationFrame(this.chaseHandle);
    this.chaseHandle = 0;
    this.chaseWanted = false;
    this.chaseSeenSeq = -1;
    this.unstickGutter = undefined;
    this.gutterX = undefined;
    this.gutterSticky = undefined;
    super.destroy(shouldDestroyAllElements);
  }

  override getRenderedRange(
    viewportTop?: number,
    viewportLeft?: number,
  ): { top: number; bottom: number; leftPx: number; rightPx: number } {
    // `SlickGrid`'s constructor calls `init()`, which renders and calls this before subclass field
    // initialisers run: `velocity`, `mountedColumnCount`, `chaseWanted` and `lastRenderedRowBounds`
    // are `undefined`; reads tolerate it.
    const range = super.getVisibleRange(viewportTop, viewportLeft);
    const { pxPerFrame, direction } = this.velocity
      ? this.velocity()
      : { pxPerFrame: 0, direction: 0 as const };
    // `render()` is the only shipped caller of `getRenderedRange()`, so reporting here stays 1:1
    // with a render.
    scrollTrace.noteRunwayVelocity(pxPerFrame);
    const dataLength = this.getDataLength();
    const rowHeight = this.getOptions().rowHeight ?? 28;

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

    // The previous returned range proxies SlickGrid's `rowsCache` (`cleanupRows` keeps exactly it;
    // `enableCellRowSpan` is off).
    const prev = this.lastRenderedRowBounds ?? { start: 0, end: -1 };

    const mustNewRows = countNewRows(mustStart, mustEnd, prev.start, prev.end);

    // Per-call budget in rows: MAX_NEW_CELLS_PER_RENDER over the mounted column count.
    const budgetRows = Math.floor(
      MAX_NEW_CELLS_PER_RENDER / Math.max(1, this.mountedColumnCount || 1),
    );

    let start: number;
    let end: number;
    if (mustEnd < mustStart) {
      start = 0;
      end = -1;
    } else if (mustNewRows >= budgetRows) {
      // Even the floor is expensive: accept viewport-bounded cost and defer all runway to the
      // chase.
      start = mustStart;
      end = mustEnd;
    } else {
      // Expand from `must` toward `target`, lead side first, until `target` or the budget runs out;
      // a row inside `prev` is free. The runway part is also capped by
      // MAX_NEW_LEAD_CELLS_PER_RENDER.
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
      // Backward (direction < 0) leads on the start side, else the end side, as in
      // `rowRangeBounds`.
      if (direction < 0) {
        growStart(target.start);
        growEnd(target.end);
      } else {
        growEnd(target.end);
        growStart(target.start);
      }
    }

    // A range narrower than `target` wants a catch-up render; recomputed per call, so no queue of
    // stale ranges.
    this.chaseWanted = end >= start && (start > target.start || end < target.end);
    if (this.chaseWanted) this.scheduleChase();

    this.lastRenderedRowBounds = { start, end };
    const { leftPx, rightPx } = clampColumnOverscan(
      range.leftPx,
      range.rightPx,
      OVERSCAN_PX,
      this.canvasWidth,
    );
    // Row budget's column divisor, approximated from this render's column window and average width
    // (one frame stale): SlickGrid has no column virtualizer.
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

  /**
   * Renders for the viewport's current scroll offsets after a direct `scrollTop`/`scrollLeft`
   * write, before the event lands.
   */
  syncToViewportScroll(): void {
    this.handleScroll();
    this.render();
  }

  /**
   * `render()` is synchronous, so report its duration to `scrollTrace.noteRenderMs` rather than via
   * `nextTick`. Chase logic runs inside `super.render()`, so timing covers chase catch-ups.
   */
  override render(): void {
    const start = performance.now();
    window.__kiraGridScrollWorkStart?.(start);
    super.render();
    // Rows (re)built while scrolled sideways outside the sticky phase start at x=0.
    if (!this.gutterSticky && this.gutterX) this.placeGutterCells(this.gutterX);
    scrollTrace.noteRenderMs(performance.now() - start);
  }
}
