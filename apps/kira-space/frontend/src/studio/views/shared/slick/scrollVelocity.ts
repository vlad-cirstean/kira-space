// recordOffsetSample/velocity, shared by SlickGridHost.vue and ConsoleSlickGrid.vue. Plain mutable
// state, not refs: read only from KiraSlickGrid's `velocity` callback inside getRenderedRange,
// outside Vue's reactivity graph; a ref-backed version would pay tracking cost per render.
const MAX_PLAUSIBLE_ROW_VELOCITY_PX_PER_FRAME = 800;

export interface ScrollVelocityTracker {
  recordOffsetSample(offset: number, now: number): void;
  velocity(): { pxPerFrame: number; direction: 1 | -1 | 0 };
  /** `grid.lastScrollEventAt`'s reader (the chase quiescence gate). */
  lastScrollEventAt(): number;
  /** Seeds the sampler's baseline at mount (after the restored scroll position, before the first
   *  render) so a tab's first gesture has a `prev` sample. A raw set, not recordOffsetSample: at
   *  mount `lastOffset` and a fresh tab's scrollTop are both 0, so the dedupe would skip seeding. */
  seed(offset: number, now: number): void;
}

/** `getViewportEl` mirrors each host's `viewportEl` variable, read lazily (null until mount). */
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

  // The dedupe makes pulling safe: a scroll that did not move the vertical offset (a horizontal
  // scroll fires this listener too) is not a sample, and without it a listener sample after a pull
  // of the same position would shift `prev` up to `last` and read the next delta as 0.
  function recordOffsetSample(offset: number, now: number): void {
    if (freshVelocitySample() && offset === lastOffset) return;
    prevOffset = lastOffset;
    prevOffsetT = lastOffsetT;
    lastOffset = offset;
    lastOffsetT = now;
  }

  // Sample at the point of consumption, not one listener too late. One `scrollTop` read per render
  // pass, reached from `_handleScroll` which has just read scrollHeight/clientHeight/etc. off the
  // same element, so layout is already flushed.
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
