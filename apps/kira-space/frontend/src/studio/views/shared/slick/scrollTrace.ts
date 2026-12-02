// Real-fling scroll trace, driven by a human on real hardware. Other scroll measurements
// (tests/ui/support/measure.ts) drive `scrollTop` from the main thread, so the DOM offset and the
// main thread's knowledge of it always match; the symptom (the compositor showing a position the
// main thread has not rendered, since WebKit's scrolling thread moves the composited layer
// independently during momentum scroll) cannot occur there. This module reads the live DOM during a
// real trackpad fling from the packaged app's DevTools (View > Open DevTools, a dev build,
// internal/shell/menutemplate.go). Not a tests/ui/ instrument and not gated in CI. Reachable at
// `window.__kiraScrollTrace`, wired from SlickGridHost.vue's registerGrid/noteScrollEvent/
// noteRenderMs calls.
//
// Usage (Web Inspector console, one hard two-finger flick between the two calls):
//   __kiraScrollTrace.start()
//   copy(JSON.stringify(__kiraScrollTrace.stop()))
import { copyOrReportError } from '@workbench/behaviour/clipboard';
import { logWarn } from '@workbench/bridge/log';

interface ScrollTraceEvent {
  /** el.scrollTop at the moment this native `scroll` event was handled. */
  offset: number;
  /** performance.now() at the moment this native `scroll` event was handled. */
  t: number;
  /**
   * Whether this event's timestamp falls after the rAF tick it was bucketed into. `scroll` does not
   * always dispatch before "run the animation frame callbacks" in a rendering update: a WebKit
   * wheel/compositor-driven scroll showed `afterRaf: true` on essentially every event (131 of 131
   * doubled frames), the opposite of a `scrollTop +=` write inside a rAF callback. The ordering is
   * engine- and input-path-dependent, so the fix (`CHASE_QUIET_MS`) does not depend on it (see
   * kiraSlickGrid.ts `scheduleChase`). `true` on a real-Mac trace is expected, not a bug signal.
   */
  afterRaf: boolean;
}

interface ScrollTraceFrame {
  /** requestAnimationFrame's own timestamp for this tick. */
  t: number;
  /** Native `scroll` events since the previous rAF tick. If ever > 1, a browser fired more than one
   *  scroll per frame. */
  scrollEvents: number;
  scrollTopAtEvent: ScrollTraceEvent[];
  /** |delta offset| since the previous rAF tick, in px, from a real macOS momentum scroll. */
  pxPerFrame: number;
  /** Whether either virtualizer's onChange fired since the previous rAF tick. */
  notified: boolean;
  mountedTop: number;
  mountedBottom: number;
  liveScrollTop: number;
  clientHeight: number;
  /** max(0, mountedTop - liveScrollTop) + max(0, liveScrollTop + clientHeight - mountedBottom):
   *  how much of the viewport the mounted row band fails to cover, read from the live DOM during a
   *  real scroll (sandbox measurements cannot see the compositor-ahead condition). */
  uncoveredPx: number;
  /** Wall time since the previous rAF tick, in ms. 0 on the first frame of a recording. */
  frameMs: number;
  /** Render passes (Vue notify-and-flush cycles, or KiraSlickGrid render() calls) completed since
   *  the previous tick. A self-scheduled catch-up render sharing a frame with a scroll-driven one
   *  shows up as > 1. */
  renderCount: number;
  /** SUM of this frame's render passes' durations (Vue: nextTick wall time per notify; SlickGrid:
   *  KiraSlickGrid.render()'s performance.now() delta per call). Resets to 0 every tick, so a frame
   *  with `renderCount === 0` reports 0. */
  renderMs: number;
  /**
   * The largest velocity, in px/frame, any of this frame's render passes fed into the runway
   * arithmetic (`columns.ts`'s `rowRangeBounds`). 0 when nothing rendered or the render read "at
   * rest".
   *
   * Not `pxPerFrame` (what the viewport moved): the gap is the runway's input lag. A frame with
   * `runwayVelocity === 0` while `pxPerFrame` is a plausible fling delta sized its runway as if the
   * grid were standing still (the gesture-onset defect; `summary.staleVelocityFrames` tallies
   * those). Reported by `KiraSlickGrid.getRenderedRange`.
   */
  runwayVelocity: number;
  /** Mounted [data-testid="grid-row"] count. */
  rows: number;
}

interface ScrollTraceStats {
  p50: number;
  p95: number;
  max: number;
  /** Pacing is about spread, not a percentile: p50/p95/max cannot say how uneven it is, so both
   *  moments are reported. */
  mean: number;
  stddev: number;
}

interface ScrollTraceSummary {
  pxPerFrame: ScrollTraceStats;
  uncoveredPx: ScrollTraceStats;
  renderMs: ScrollTraceStats;
  /** The frame-duration series' stats (see ScrollTraceFrame.frameMs). */
  frameMs: ScrollTraceStats;
  /** scrollEvents-per-frame to how many frames saw that count. */
  scrollEventsHistogram: Record<number, number>;
  /** renderCount-per-frame to how many frames saw that count. A key >= 2 during a live scroll is
   *  the doubling the chase gate removes; T1/T3 (tests/ui/slick-grid.spec.ts) gate this field. */
  renderCountHistogram: Record<number, number>;
  /** The runway's velocity input as a series (see ScrollTraceFrame.runwayVelocity). Compare its
   *  `mean`/`p95` against `pxPerFrame`'s: a persistent shortfall is a persistent runway shortfall. */
  runwayVelocity: ScrollTraceStats;
  /**
   * Frames rendered while the viewport was measurably moving but with the runway sized at zero
   * velocity (`renderCount > 0 && pxPerFrame > 0 && runwayVelocity === 0`), the gesture-onset
   * defect's direct signal: ~one frame per rest-to-motion transition before the fix, 0 for a real
   * fling after.
   *
   * Caveat: the host's sampler reports "at rest" for a delta above
   * `MAX_PLAUSIBLE_ROW_VELOCITY_PX_PER_FRAME` (800 px/frame, a scrollbar click or programmatic jump),
   * so a discrete jump also lands here. Read it beside `pxPerFrame.max`.
   */
  staleVelocityFrames: number;
}

export interface ScrollTraceResult {
  frames: ScrollTraceFrame[];
  summary: ScrollTraceSummary;
}

let recording = false;
let rafId = 0;
let gridEl: HTMLElement | null = null;
// Mounted-row selector for `measureMountedBand`; SlickGridHost.vue's rows carry the same testid.
let mountedRowSelector = '[data-testid="grid-row"]';

let pendingEvents: { offset: number; t: number }[] = [];
let pendingNotified = false;
// Accumulators, drained and reset by every tick() (a sticky value would report the previous frame's
// duration on a no-render frame and only the second render's cost on a doubled frame).
let pendingRenderMs = 0;
let pendingRenderCount = 0;
// Drained and reset by every tick(), like the accumulators above.
let pendingRunwayVelocity = 0;
let prevRafT = 0;
let prevLiveScrollTop = 0;
let frames: ScrollTraceFrame[] = [];

/** Called from SlickGridHost.vue's onMounted/onUnmounted. At most one grid is mounted at a time
 *  (MainView.vue keys its DataView by tab id), so one module-level target is enough. `rowSelector`
 *  is the mounted-row query for `measureMountedBand`. */
export function registerGrid(el: HTMLElement, rowSelector = '[data-testid="grid-row"]'): void {
  gridEl = el;
  mountedRowSelector = rowSelector;
}

export function unregisterGrid(el: HTMLElement): void {
  if (gridEl === el) gridEl = null;
}

/** Called from the grid's onScroll on every native `scroll` event; a single array push behind a
 *  boolean when not recording (inert until start()). */
export function noteScrollEvent(offset: number, t: number): void {
  if (!recording) return;
  pendingEvents.push({ offset, t });
}

/** For a synchronous render pass (SlickGrid: no Vue patch/flush) the caller has the duration in
 *  hand; report it directly. Called from KiraSlickGrid's `render()` override, including
 *  chase-scheduled catch-ups, so two calls in one frame both accumulate. */
export function noteRenderMs(ms: number): void {
  if (!recording) return;
  pendingNotified = true;
  pendingRenderMs += ms;
  pendingRenderCount++;
}

/** Called from `KiraSlickGrid.getRenderedRange` with the velocity it handed `rowRangeBounds`. Keeps
 *  the largest value this frame: a quiescent catch-up render legitimately reads 0, and a frame with
 *  both it and a scroll-driven render must not report the runway sized at rest. */
export function noteRunwayVelocity(pxPerFrame: number): void {
  if (!recording) return;
  if (pxPerFrame > pendingRunwayVelocity) pendingRunwayVelocity = pxPerFrame;
}

// slickgrid 6 positions rows with `transform: translateY(Npx)` only; `offsetTop` ignores transforms.
const ROW_TRANSLATE_Y = /translateY\((-?[\d.]+)px\)/;
function rowTop(row: HTMLElement): number {
  return Number(ROW_TRANSLATE_Y.exec(row.style.transform)?.[1] ?? 0);
}

function measureMountedBand(el: HTMLElement): { top: number; bottom: number; rows: number } {
  const rows = el.querySelectorAll<HTMLElement>(mountedRowSelector);
  if (rows.length === 0) return { top: 0, bottom: 0, rows: 0 };
  let top = Number.POSITIVE_INFINITY;
  let bottom = Number.NEGATIVE_INFINITY;
  for (const row of rows) {
    const rowY = rowTop(row);
    if (rowY < top) top = rowY;
    const end = rowY + row.offsetHeight;
    if (end > bottom) bottom = end;
  }
  return { top, bottom, rows: rows.length };
}

function tick(rafT: number): void {
  if (!recording) return;

  const events = pendingEvents;
  pendingEvents = [];
  const notified = pendingNotified;
  pendingNotified = false;
  // Drain and reset every tick, unconditionally: a no-render frame sees renderCount 0 / renderMs 0.
  const renderMs = pendingRenderMs;
  pendingRenderMs = 0;
  const renderCount = pendingRenderCount;
  pendingRenderCount = 0;
  const runwayVelocity = pendingRunwayVelocity;
  pendingRunwayVelocity = 0;
  const frameMs = prevRafT ? rafT - prevRafT : 0;
  prevRafT = rafT;

  const el = gridEl;
  const liveScrollTop = el?.scrollTop ?? 0;
  const clientHeight = el?.clientHeight ?? 0;
  const band = el ? measureMountedBand(el) : { top: 0, bottom: 0, rows: 0 };
  const canvasTop = el?.querySelector<HTMLElement>('.grid-canvas')?.offsetTop ?? 0;
  const uncoveredPx = el
    ? Math.max(0, band.top - liveScrollTop) +
      Math.max(0, liveScrollTop + clientHeight - canvasTop - band.bottom)
    : 0;
  const pxPerFrame = Math.abs(liveScrollTop - prevLiveScrollTop);
  prevLiveScrollTop = liveScrollTop;

  frames.push({
    t: rafT,
    scrollEvents: events.length,
    scrollTopAtEvent: events.map((e) => ({ offset: e.offset, t: e.t, afterRaf: e.t > rafT })),
    pxPerFrame,
    notified,
    mountedTop: band.top,
    mountedBottom: band.bottom,
    liveScrollTop,
    clientHeight,
    uncoveredPx,
    frameMs,
    renderCount,
    renderMs,
    runwayVelocity,
    rows: band.rows,
  });

  rafId = requestAnimationFrame(tick);
}

function percentile(values: number[], p: number): number {
  if (values.length === 0) return 0;
  const sorted = [...values].sort((a, b) => a - b);
  const idx = Math.min(sorted.length - 1, Math.floor((p / 100) * sorted.length));
  return sorted[idx] ?? 0;
}

function stats(values: number[]): ScrollTraceStats {
  const mean = values.length ? values.reduce((sum, v) => sum + v, 0) / values.length : 0;
  const variance = values.length
    ? values.reduce((sum, v) => sum + (v - mean) ** 2, 0) / values.length
    : 0;
  return {
    p50: percentile(values, 50),
    p95: percentile(values, 95),
    max: values.length ? Math.max(...values) : 0,
    mean,
    stddev: Math.sqrt(variance),
  };
}

function summarize(fr: ScrollTraceFrame[]): ScrollTraceSummary {
  const scrollEventsHistogram: Record<number, number> = {};
  const renderCountHistogram: Record<number, number> = {};
  let staleVelocityFrames = 0;
  for (const f of fr) {
    scrollEventsHistogram[f.scrollEvents] = (scrollEventsHistogram[f.scrollEvents] ?? 0) + 1;
    renderCountHistogram[f.renderCount] = (renderCountHistogram[f.renderCount] ?? 0) + 1;
    if (f.renderCount > 0 && f.pxPerFrame > 0 && f.runwayVelocity === 0) staleVelocityFrames++;
  }
  return {
    pxPerFrame: stats(fr.map((f) => f.pxPerFrame)),
    uncoveredPx: stats(fr.map((f) => f.uncoveredPx)),
    renderMs: stats(fr.map((f) => f.renderMs)),
    frameMs: stats(fr.map((f) => f.frameMs)),
    scrollEventsHistogram,
    renderCountHistogram,
    runwayVelocity: stats(fr.map((f) => f.runwayVelocity)),
    staleVelocityFrames,
  };
}

export function start(): void {
  recording = true;
  frames = [];
  pendingEvents = [];
  pendingNotified = false;
  pendingRenderMs = 0;
  pendingRenderCount = 0;
  pendingRunwayVelocity = 0;
  prevRafT = 0;
  prevLiveScrollTop = gridEl?.scrollTop ?? 0;
  if (rafId) cancelAnimationFrame(rafId);
  rafId = requestAnimationFrame(tick);
}

export function stop(): ScrollTraceResult | null {
  if (!recording) {
    console.warn('__kiraScrollTrace.stop(): not recording — call start() first');
    return null;
  }
  recording = false;
  if (rafId) cancelAnimationFrame(rafId);
  rafId = 0;

  const result: ScrollTraceResult = { frames, summary: summarize(frames) };
  // Best-effort: the console return value is the primary output.
  void copyOrReportError(JSON.stringify(result), (message) =>
    logWarn('scrollTrace', 'clipboard write failed', message),
  );
  return result;
}
