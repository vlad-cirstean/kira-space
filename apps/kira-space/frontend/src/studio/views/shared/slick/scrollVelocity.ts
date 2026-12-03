// Plain mutable state, not refs: read only from KiraSlickGrid's `velocity` callback outside Vue's
// reactivity graph; refs would pay tracking per render.
const MAX_PLAUSIBLE_ROW_VELOCITY_PX_PER_FRAME = 800;

export interface ScrollVelocityTracker {
  recordOffsetSample(offset: number, now: number): void;
  velocity(): { pxPerFrame: number; direction: 1 | -1 | 0 };
  lastScrollEventAt(): number;
  /**
   * Seeds the baseline at mount so a first gesture has a `prev` sample; a raw set, since the dedupe
   * would skip it.
   */
  seed(offset: number, now: number): void;
}

/** `getViewportEl` mirrors each host's `viewportEl`, read lazily (null until mount). */
export function createScrollVelocityTracker(
  getViewportEl: () => HTMLElement | null,
): ScrollVelocityTracker {
  let lastOffset = 0;
  let lastOffsetT = 0;
  let prevOffset = 0;
  let prevOffsetT = 0;

  function freshVelocitySample(): boolean {
    return window.__kiraGridTuning?.freshVelocitySampleOverride ?? true;
  }

  // The dedupe makes pulling safe: without it a pull of the same position would shift `prev` to
  // `last` and read delta 0.
  function recordOffsetSample(offset: number, now: number): void {
    if (freshVelocitySample() && offset === lastOffset) return;
    prevOffset = lastOffset;
    prevOffsetT = lastOffsetT;
    lastOffset = offset;
    lastOffsetT = now;
  }

  // Sample at the point of consumption: one `scrollTop` read per render pass, from `_handleScroll`
  // after layout flushed.
  function velocity(): { pxPerFrame: number; direction: 1 | -1 | 0 } {
    const viewportEl = getViewportEl();
    if (freshVelocitySample() && viewportEl) {
      recordOffsetSample(viewportEl.scrollTop, performance.now());
    }
    const dt = lastOffsetT - prevOffsetT;
    if (!prevOffsetT || dt <= 0 || performance.now() - lastOffsetT > 150) {
      return { pxPerFrame: 0, direction: 0 };
    }
    const delta = lastOffset - prevOffset;
    const pxPerFrame = Math.abs(delta);
    if (pxPerFrame > MAX_PLAUSIBLE_ROW_VELOCITY_PX_PER_FRAME)
      return { pxPerFrame: 0, direction: 0 };
    return { pxPerFrame, direction: delta > 0 ? 1 : delta < 0 ? -1 : 0 };
  }

  function lastScrollEventAt(): number {
    return lastOffsetT;
  }

  function seed(offset: number, now: number): void {
    lastOffset = offset;
    lastOffsetT = now;
  }

  return { recordOffsetSample, velocity, lastScrollEventAt, seed };
}
