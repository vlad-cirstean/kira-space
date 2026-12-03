import type { Page } from '@playwright/test';

export function percentile(values: number[], p: number): number {
  if (values.length === 0) return 0;
  const sorted = [...values].sort((a, b) => a - b);
  const idx = Math.min(sorted.length - 1, Math.floor((p / 100) * sorted.length));
  return sorted[idx];
}

/** Nearest-rank percentile: the smallest sample with at least p% of the samples at or below it.
 *  `percentile` above indexes `floor(p/100 * n)`, which is the maximum for p95 at n = 20, so a
 *  single GC pause or late frame (about 1 in 500 samples at idle) failed the gate. */
export function percentileNearestRank(values: number[], p: number): number {
  if (values.length === 0) return 0;
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.max(0, Math.ceil((p / 100) * sorted.length) - 1)];
}

/**
 * MutationObserver callbacks are microtasks, so resolution is sub-millisecond; a
 * requestAnimationFrame poll would quantise every result to a ~16.7 ms multiple and could never
 * demonstrate a 50 ms budget, let alone 8 ms.
 */
export function measureClickToDom(
  page: Page,
  opts: {
    click: string;
    observe: string;
    until: { selector: string; text?: string; minCount?: number };
    timeoutMs?: number;
  },
): Promise<number> {
  const { click, observe, until, timeoutMs = 5000 } = opts;
  return page.evaluate(
    ({ click, observe, until, timeoutMs }) => {
      return new Promise<number>((resolve, reject) => {
        const clickEl = document.querySelector<HTMLElement>(click);
        const observeEl = document.querySelector<HTMLElement>(observe);
        if (!clickEl || !observeEl) {
          reject(
            new Error(`measureClickToDom: target not found (click=${click}, observe=${observe})`),
          );
          return;
        }

        function isDone(): boolean {
          if (until.minCount !== undefined) {
            return document.querySelectorAll(until.selector).length >= until.minCount;
          }
          const target = document.querySelector(until.selector);
          if (!target) return false;
          if (until.text !== undefined) return (target.textContent ?? '').includes(until.text);
          return true;
        }

        const timer = setTimeout(() => {
          observer.disconnect();
          reject(new Error(`measureClickToDom: timed out waiting for ${until.selector}`));
        }, timeoutMs);

        const observer = new MutationObserver(() => {
          if (!isDone()) return;
          clearTimeout(timer);
          observer.disconnect();
          resolve(performance.now() - start);
        });
        observer.observe(observeEl, { childList: true, subtree: true, characterData: true });

        const start = performance.now();
        clickEl.click();
      });
    },
    { click, observe, until, timeoutMs },
  );
}

export interface ScrollResponseDeltas {
  /** `KiraSlickGrid.render()` entry's __kiraGridScrollWorkStart mark → MutationObserver callback (see below). */
  workDeltas: number[];
  /** The original end-to-end number: synchronous trigger → MutationObserver callback. */
  e2eDeltas: number[];
}

/**
 * Per scroll step: returns an end-to-end delta (synchronous `scrollTop` assignment to first MutationObserver callback, the
 * "trigger to DOM commit" shape every other budget here uses) and a work-only delta that isolates the app's main-thread
 * work from browser frame-scheduling delay.
 *
 * The end-to-end number alone conflates two frame-scheduling waits that are not app work: a script-driven `scrollTop`
 * change's `scroll` event is deferred to Chromium's next "update the rendering" step (the rAF cadence), and the grid's
 * onScroll coalesces bursty scroll events inside its own requestAnimationFrame callback, a second hop. Confirmed by
 * starting a step right after a frame boundary (double-rAF wait): every sample jumped to a full frame period. SPEC.md's 8ms
 * figure is "(120 Hz displays)", a per-frame work budget, so gating on end-to-end reintroduces the vsync floor on an
 * environment with no real 120Hz cadence.
 *
 * The work-only delta starts its clock at the __kiraGridScrollWorkStart mark (apps/kira-space/frontend/src/studio/main.ts's
 * Window augmentation; called at the top of `KiraSlickGrid.render()`, after the scheduling hops and scrollRenderThrottling
 * wait), keeping the MutationObserver end signal. If no mark arrives for a step (it is set only once a test defines the
 * hook), workDeltas falls back to the e2e start so the promise still resolves with a sane, if inflated, number.
 */
// One axis parameter, not a second function: budgets.spec.ts and startup.spec.ts must produce numbers with identical
// instrumentation. Default 'vertical' keeps the existing call site (scrollTop) unchanged.
export function measureScrollResponses(
  page: Page,
  gridSelector: string,
  steps: number,
  axis: 'vertical' | 'horizontal' = 'vertical',
): Promise<ScrollResponseDeltas> {
  return page.evaluate(
    ({ gridSelector, steps, axis }) => {
      const el = document.querySelector<HTMLElement>(gridSelector);
      if (!el) throw new Error(`measureScrollResponses: ${gridSelector} not found`);
      const prop = axis === 'horizontal' ? 'scrollLeft' : 'scrollTop';
      const total =
        axis === 'horizontal'
          ? Math.max(0, el.scrollWidth - el.clientWidth)
          : Math.max(0, el.scrollHeight - el.clientHeight);

      const w = window as unknown as { __kiraGridScrollWorkStart?: (t: number) => void };

      function step(target: number): Promise<{ work: number; e2e: number }> {
        return new Promise((resolve, reject) => {
          const timer = setTimeout(() => {
            w.__kiraGridScrollWorkStart = undefined;
            observer.disconnect();
            reject(new Error('measureScrollResponses: step timed out'));
          }, 5000);

          let workStart = 0;
          w.__kiraGridScrollWorkStart = (t: number) => {
            workStart = t;
          };

          const observer = new MutationObserver(() => {
            clearTimeout(timer);
            w.__kiraGridScrollWorkStart = undefined;
            observer.disconnect();
            const end = performance.now();
            resolve({ work: end - (workStart || start), e2e: end - start });
          });
          observer.observe(el as HTMLElement, { childList: true, subtree: true, attributes: true });

          const start = performance.now();
          (el as HTMLElement)[prop] = target;
        });
      }

      return (async () => {
        const workDeltas: number[] = [];
        const e2eDeltas: number[] = [];
        for (let i = 1; i <= steps; i++) {
          const { work, e2e } = await step(Math.round((total * i) / steps));
          workDeltas.push(work);
          e2eDeltas.push(e2e);
        }
        return { workDeltas, e2eDeltas };
      })();
    },
    { gridSelector, steps, axis },
  );
}

export interface SustainedScrollResult {
  /** The requested velocity this ladder rung was run at, echoed back for the caller's own logging. */
  velocity: number;
  uncoveredPx: number[];
}

/**
 * Still not proof the real symptom is gone: this harness drives `scrollTop` from the main thread,
 * so the DOM scroll offset and the main thread's knowledge of it are equal by construction.
 */
export function measureSustainedScroll(
  page: Page,
  gridSelector: string,
  opts: { pxPerFrame: number; frames: number },
): Promise<SustainedScrollResult> {
  const { pxPerFrame, frames } = opts;
  return page.evaluate(
    ({ gridSelector, pxPerFrame, frames }) => {
      const found = document.querySelector<HTMLElement>(gridSelector);
      if (!found) throw new Error(`measureSustainedScroll: ${gridSelector} not found`);
      const el = found;
      const maxScrollTop = Math.max(0, el.scrollHeight - el.clientHeight);

      function uncoveredPx(): number {
        const rows = document.querySelectorAll<HTMLElement>('[data-testid="grid-row"]');
        const viewStart = el.scrollTop;
        // The sticky header sits above the canvas inside the scroller; row offsets are canvas-relative.
        const canvasTop = el.querySelector<HTMLElement>('.grid-canvas')?.offsetTop ?? 0;
        const viewEnd = viewStart + el.clientHeight - canvasTop;
        if (rows.length === 0) return Math.max(0, viewEnd - viewStart);
        let mountedStart = Number.POSITIVE_INFINITY;
        let mountedEnd = Number.NEGATIVE_INFINITY;
        for (const row of rows) {
          // slickgrid 6 positions rows with translateY; offsetTop ignores transforms.
          const rowY = Number(/translateY\((-?[\d.]+)px\)/.exec(row.style.transform)?.[1] ?? 0);
          if (rowY < mountedStart) mountedStart = rowY;
          const end = rowY + row.offsetHeight;
          if (end > mountedEnd) mountedEnd = end;
        }
        const above = Math.max(0, mountedStart - viewStart);
        const below = Math.max(0, viewEnd - mountedEnd);
        return above + below;
      }

      return new Promise<{ velocity: number; uncoveredPx: number[] }>((resolve) => {
        const uncovered: number[] = [];
        let f = 0;
        function tick(): void {
          el.scrollTop = Math.min(maxScrollTop, el.scrollTop + pxPerFrame);
          uncovered.push(uncoveredPx());
          f++;
          if (f < frames) requestAnimationFrame(tick);
          else resolve({ velocity: pxPerFrame, uncoveredPx: uncovered });
        }
        requestAnimationFrame(tick);
      });
    },
    { gridSelector, pxPerFrame, frames },
  );
}
