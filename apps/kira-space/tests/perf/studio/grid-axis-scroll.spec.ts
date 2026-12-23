import { webLocator } from '@workbench/testing/ui/webOnly';
import { expect, studioTest as test } from '../../ui/fixtures';
import { gridScroller } from '../../ui/studio/support/grid';
import { CONTROL, connectAndOpenSpikeGrid, PORT } from '../../ui/studio/support/spikeGrid';

// Spike grid (1000 x 61): scroll dispatch ms per event for sideways, vertical and diagonal drives,
// one step per rAF. Report-only. After `bun run build:test`, run
// `bunx playwright test --config=apps/kira-space/playwright.perf.config.ts --project=perf
// grid-axis-scroll`.
// TRACE=1 also reports `renderMs` per frame from __kiraScrollTrace (heavier; can stall a loaded
// run).
const TRACE = process.env.TRACE === '1';
const STEPS = 120;
const ROUNDS = 3;
const SCENARIOS = [
  { name: 'horizontal', dy: 0, dx: 40 },
  { name: 'vertical', dy: 120, dx: 0 },
  { name: 'diagonal', dy: 120, dx: 3 },
];

interface AxisSample {
  dispatchMs: number[];
  renderMs: number;
}

function quantile(sorted: number[], q: number): number {
  return sorted[Math.min(sorted.length - 1, Math.floor(sorted.length * q))];
}

test('perf: grid scroll dispatch per axis', async ({ relaunch }) => {
  test.setTimeout(180_000);
  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await page.setViewportSize({ width: 1440, height: 900 });
  await connectAndOpenSpikeGrid(page);
  const viewport = webLocator(gridScroller(page));
  const cells = await viewport.evaluate((el) => el.querySelectorAll('.slick-cell').length);
  console.log(`PERF axis mounted cells ${cells}`);

  for (const sc of SCENARIOS) {
    const all: number[] = [];
    let renderSum = 0;
    for (let round = 0; round < ROUNDS; round++) {
      await viewport.evaluate((el) => {
        el.scrollTop = 0;
        el.scrollLeft = 0;
      });
      await page.evaluate(() => new Promise((r) => setTimeout(r, 400)));
      const sample = await viewport.evaluate(
        (el, { dy, dx, steps, trace }): Promise<AxisSample> =>
          new Promise((resolve) => {
            const dispatchMs: number[] = [];
            let start = 0;
            // Capture on window fires before SlickGrid's handler; the bubble listener added after
            // mount fires after SlickGrid's and the host's, and its `scrollTop` read forces style.
            const onStart = (): void => {
              start = performance.now();
            };
            const onEnd = (): void => {
              void el.scrollTop;
              dispatchMs.push(performance.now() - start);
            };
            window.addEventListener('scroll', onStart, true);
            el.addEventListener('scroll', onEnd);
            if (trace) window.__kiraScrollTrace?.start();
            // rAF alone stalls in a loaded headless WebKit; the timer keeps the drive moving.
            const frame = (fn: () => void): void => {
              let ran = false;
              const once = (): void => {
                if (ran) return;
                ran = true;
                fn();
              };
              requestAnimationFrame(once);
              setTimeout(once, 100);
            };
            let i = 0;
            const tick = (): void => {
              el.scrollTop += dy;
              el.scrollLeft += dx;
              if (++i < steps) {
                frame(tick);
                return;
              }
              frame(() =>
                frame(() => {
                  window.removeEventListener('scroll', onStart, true);
                  el.removeEventListener('scroll', onEnd);
                  let result: ReturnType<NonNullable<typeof window.__kiraScrollTrace>['stop']> =
                    null;
                  try {
                    if (trace) result = window.__kiraScrollTrace?.stop() ?? null;
                  } catch {
                    // renderMs is secondary; the dispatch numbers must still resolve.
                  }
                  const frames = result?.frames ?? [];
                  const renderMs = frames.length
                    ? frames.reduce((s, f) => s + f.renderMs, 0) / frames.length
                    : 0;
                  resolve({ dispatchMs, renderMs });
                }),
              );
            };
            frame(tick);
          }),
        { dy: sc.dy, dx: sc.dx, steps: STEPS, trace: TRACE },
      );
      all.push(...sample.dispatchMs);
      renderSum += sample.renderMs;
    }
    expect(all.length).toBeGreaterThan(0);
    const sorted = [...all].sort((a, b) => a - b);
    const mean = all.reduce((s, v) => s + v, 0) / all.length;
    console.log(
      `PERF axis ${sc.name} mean ${mean.toFixed(2)} p50 ${quantile(sorted, 0.5).toFixed(2)} p95 ${quantile(sorted, 0.95).toFixed(2)} ms per scroll event (${all.length} events), renderMs/frame ${TRACE ? (renderSum / ROUNDS).toFixed(2) : 'n/a'}`,
    );
  }
});
