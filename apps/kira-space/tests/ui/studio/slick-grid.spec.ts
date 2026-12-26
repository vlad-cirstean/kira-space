import type { ControlSnapshot, PortSnapshot } from '../../ipc/support/types';
import {
  ancestorByClass,
  clipboard,
  expect,
  part,
  scroll,
  settle,
  style,
  studioTest as test,
  type UiLocator,
  type UiPage,
  webEval,
} from '../fixtures';
import { expectResponsive, resetFreezeProbe } from '../support/freezeProbe';
import { primaryChord } from './support/chord';
import { installClipboardShim } from './support/clipboard';
import { connectAndExpand } from './support/connect';
import { newConnectionControl, postgresCreateArgs } from './support/connectionArgs';
import {
  cellNavButton,
  gridCell,
  gridRow,
  gridScroller,
  gutterCell,
  headerCell,
  mutationsForScroll,
  rightViewport,
} from './support/grid';
import {
  expectActiveCellClearsGutter,
  expectWheelOverGutterScrolls,
} from './support/gutterScenarios';
import {
  BIG_ROWS_PATH,
  bigRowsFixture,
  bigRowsHugePage,
  ORDER_ITEMS_PATH,
  orderItemsFixture,
  postgresConnectionSummary,
} from './support/postgresFixture';
import {
  CONTROL,
  connectAndOpenSpikeGrid,
  PORT,
  ROW_COUNT,
  SPIKE_GRID_PATH,
} from './support/spikeGrid';
import { findRow, openRowMenu, settleFrames } from './support/tree';

// Sandbox-provable exit criteria for SlickGrid, the only engine `relaunch()` boots.

async function reopenSpikeGridTab(
  page: import('@workbench/testing/ui/driver/api').UiPage,
): Promise<void> {
  await openRowMenu(page, SPIKE_GRID_PATH);
  await page.click('[data-testid="menu-item-open-data-new-tab"]');
  await expect
    .poll(async () => page.locator(`[data-testid="data-grid"] ${part('grid-cell')}`).count(), {
      timeout: 15_000,
    })
    .toBeGreaterThan(0);
}

// Counts `<style>` elements with a `.slickgrid_<uid>` rule; none expected (columns use custom
// properties).
async function slickStyleTagCount(
  page: import('@workbench/testing/ui/driver/api').UiPage,
): Promise<number> {
  return webEval(
    page,
    () =>
      Array.from(document.querySelectorAll('style')).filter((s) => {
        try {
          return Array.from(s.sheet?.cssRules ?? []).some(
            (r) => 'selectorText' in r && (r as CSSStyleRule).selectorText?.includes('.slickgrid_'),
          );
        } catch {
          return false;
        }
      }).length,
  );
}

// The doubling reproduces only under `page.mouse.wheel`, not `scrollTop +=`: the paths order scroll
// render and same-frame chase differently.
type TraceFrames = readonly { renderCount: number; scrollEvents: number }[];

// A doubled frame after a scroll event still counts, so a chase racing a live scroll fails.
function doubledFramesDuringScroll(frames: TraceFrames): number[] {
  const out: number[] = [];
  frames.forEach((f, i) => {
    if (f.renderCount < 2) return;
    const prev = frames[i - 1];
    if (prev && prev.scrollEvents === 0) return;
    out.push(i);
  });
  return out;
}

async function wheelFling(
  page: import('@workbench/testing/ui/driver/api').UiPage,
  viewport: ReturnType<typeof rightViewport>,
  steps = 60,
  deltaY = 900,
): Promise<void> {
  const box = await viewport.boundingBox();
  if (!box) throw new Error('wheelFling: viewport has no bounding box');
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  for (let i = 0; i < steps; i++) {
    await page.mouse.wheel(0, deltaY);
  }
}

// A sideways drag from the middle of `box`, as a header's resize handle takes it.
async function dragFrom(
  page: UiPage,
  box: { x: number; y: number; width: number; height: number },
  by: number,
): Promise<void> {
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width / 2 + by, box.y + box.height / 2, { steps: 5 });
  await page.mouse.up();
}

const fitsItsBox = async (el: UiLocator) => {
  const { width, clientWidth } = await scroll(el).read();
  return width <= clientWidth + 1;
};

test("SlickGrid spike — §7.4(a)'s eight sandbox-provable exit criteria", { tag: '@web' }, async ({
  relaunch,
  consoleErrors,
}) => {
  // Well past Playwright's 30s default.
  test.setTimeout(300_000);
  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndOpenSpikeGrid(page);

  // Right pane column order: id, active, created_at, col1...; the frozen gutter is left only.
  await scroll(rightViewport(page)).to({ top: 0 });
  await settleFrames(page);
  function dataRow(p: import('@workbench/testing/ui/driver/api').UiPage, row: number) {
    return p.locator(
      `[data-testid="data-grid"] ${part('grid-canvas')} ${part('grid-row')}[data-row="${row}"] ${part('grid-cell')}:not(${part('grid-gutter')})`,
    );
  }
  await expect(dataRow(page, 0).nth(3)).toHaveText('row 0 col 1');
  await expect(dataRow(page, 0).nth(7)).toHaveText('row 0 col 5');
  await expect(dataRow(page, 3).nth(12)).toHaveText('row 3 col 10');
  await expect(
    page.locator(
      `[data-testid="data-grid"] ${part('grid-canvas')} ${part('grid-row')}[data-row="0"] ${part('grid-gutter')}`,
    ),
  ).toHaveText('1');

  // The class alone would pass without the `.kira-grid--row-coloring` gating class on the host
  // root.
  await expect(dataRow(page, 0).nth(0)).toHaveClass(/tc-numeric/);
  await expect(dataRow(page, 0).nth(1)).toHaveClass(/tc-boolean/);
  await expect(dataRow(page, 0).nth(2)).toHaveClass(/tc-datetime/);
  await expect(dataRow(page, 0).nth(3)).not.toHaveClass(/tc-numeric|tc-boolean|tc-datetime/);
  const [numericColor, boolColor, dateColor, textColor] = await Promise.all(
    [0, 1, 2, 3].map((i) => style(dataRow(page, 0).nth(i), 'color')),
  );
  expect(numericColor).not.toBe(textColor);
  expect(boolColor).not.toBe(textColor);
  expect(dateColor).not.toBe(textColor);
  expect(new Set([numericColor, boolColor, dateColor]).size).toBe(3);

  async function decodeCacheRows(): Promise<number> {
    return webEval(
      page,
      () =>
        (
          window as unknown as {
            __kiraRetention: () => { stores: { grid: { decodeCacheRows: number } } };
          }
        ).__kiraRetention().stores.grid.decodeCacheRows,
    );
  }
  const atRestRows = await decodeCacheRows();
  expect(atRestRows).toBeGreaterThan(0);
  expect(atRestRows).toBeLessThan(200);

  for (let i = 0; i < 15; i++) {
    const { top } = await scroll(rightViewport(page)).read();
    await scroll(rightViewport(page)).to({ top: top + 400 });
    await settle(page, 'the grid renders the step on a later frame', 30);
  }
  const afterScrollRows = await decodeCacheRows();
  expect(afterScrollRows).toBeLessThan(200);

  // Wait for the grid to go quiet (no mutations across 6 frames) before arming; a fixed sleep raced
  // convergence.
  await scroll(rightViewport(page)).to({ top: 5000 });
  const subRowMutations = await mutationsForScroll(rightViewport(page), 4); // well under a 28px row
  expect(subRowMutations).toBe(0);

  const crossRowMutations = await mutationsForScroll(rightViewport(page), 3000); // past the runway
  expect(crossRowMutations).toBeGreaterThan(0);

  const convergence = await webEval(rightViewport(page), async (el) => {
    el.scrollTop = el.scrollHeight;
    const counts: number[] = [];
    for (let i = 0; i < 10; i++) {
      await new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));
      counts.push(document.querySelectorAll('[data-testid="data-grid"] .slick-cell').length);
    }
    return counts;
  });
  expect(convergence[0]).toBeGreaterThan(0);
  // The batch cap defers the runway, so the window grows later; a single-jump render would make
  // these equal.
  expect(convergence[0]).toBeLessThan(convergence[convergence.length - 1]);

  for (const pxPerFrame of [40, 100, 200, 456]) {
    await scroll(rightViewport(page)).to({ top: 0 });
    await settle(page, 'the trace starts on a grid at rest', 50);
    for (let frame = 0; frame < 20; frame++) {
      const { top } = await scroll(rightViewport(page)).read();
      await scroll(rightViewport(page)).to({ top: top + pxPerFrame });
      await settle(page, 'one frame per paced scroll step', 16);
    }
    const cellCount = await page.locator(`[data-testid="data-grid"] ${part('grid-cell')}`).count();
    expect(cellCount).toBeLessThan(2500);
  }
  await scroll(rightViewport(page)).to({ top: 0 });

  // The mounted row band must cover the viewport height, else users scroll into blank rows.
  const slickBand = () =>
    webEval(page, () => {
      const els = Array.from(
        document.querySelectorAll<HTMLElement>('[data-testid="data-grid"] .grid-canvas .slick-row'),
      );
      let top = Number.POSITIVE_INFINITY;
      let bottom = Number.NEGATIVE_INFINITY;
      for (const el of els) {
        // slickgrid 6 positions rows with translateY; offsetTop ignores transforms.
        const y = Number(/translateY\((-?[\d.]+)px\)/.exec(el.style.transform)?.[1] ?? 0);
        if (y < top) top = y;
        const end = y + el.offsetHeight;
        if (end > bottom) bottom = end;
      }
      return { top, bottom, rows: els.length };
    });
  const viewportHeightPx = await scroll(rightViewport(page))
    .read()
    .then((s) => s.clientHeight);
  await expect
    .poll(async () => {
      const band = await slickBand();
      return band.rows > 0 ? band.bottom - band.top : Number.NEGATIVE_INFINITY;
    })
    .toBeGreaterThanOrEqual(viewportHeightPx);

  const { window: teardownPage } = await relaunch({ control: CONTROL, stream: PORT });

  const baselineStyles = await slickStyleTagCount(teardownPage);
  expect(baselineStyles).toBe(0);
  const baselineRetention = await webEval(teardownPage, () =>
    JSON.stringify((window as unknown as { __kiraRetention: () => unknown }).__kiraRetention()),
  );
  const baselineBytes = await webEval(teardownPage, () =>
    (window as unknown as { __kiraRetainedBytes: () => number }).__kiraRetainedBytes(),
  );

  await connectAndOpenSpikeGrid(teardownPage);
  expect(await slickStyleTagCount(teardownPage)).toBe(0);
  for (let i = 0; i < 5; i++) {
    if (i > 0) await reopenSpikeGridTab(teardownPage);
    await teardownPage
      .locator('[data-testid="tab"][data-active="true"] [data-testid="tab-close"]')
      .click();
    await expect(teardownPage.locator('[data-testid="tab"]')).toHaveCount(0);
  }

  await expect(teardownPage.locator(part('grid-viewport'))).toHaveCount(0);
  const closedStyles = await slickStyleTagCount(teardownPage);
  expect(closedStyles).toBe(baselineStyles);
  const closedRetention = await webEval(teardownPage, () =>
    JSON.stringify((window as unknown as { __kiraRetention: () => unknown }).__kiraRetention()),
  );
  expect(closedRetention).toBe(baselineRetention);
  const closedBytes = await webEval(teardownPage, () =>
    (window as unknown as { __kiraRetainedBytes: () => number }).__kiraRetainedBytes(),
  );
  expect(closedBytes).toBe(baselineBytes);

  expect(consoleErrors).toEqual([]);
});

// Frame-pacing gates; premise: two render() passes in 131 of 140 frames of a wheel fling under the
// old policy.
test('P22 iter2-pacing — a catch-up render never shares a frame with a scroll-driven one', {
  tag: '@web',
}, async ({ relaunch }) => {
  test.setTimeout(120_000);
  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndOpenSpikeGrid(page);
  const viewport = rightViewport(page);

  // Gates the policy: never render twice in a frame while scroll events arrive. No WKWebView timing
  // claim.
  await scroll(viewport).to({ top: 0 });
  await settle(page, 'the trace starts on a grid at rest', 50);
  await webEval(page, () => window.__kiraScrollTrace?.start());
  await wheelFling(page, viewport);
  // Trailing quiescent frames let a converging chase clear.
  await settle(page, 'trailing quiet frames let a converging chase clear', 300);
  const defaultResult = await webEval(page, () => window.__kiraScrollTrace?.stop());
  expect(defaultResult).not.toBeNull();
  expect(doubledFramesDuringScroll(defaultResult?.frames ?? [])).toEqual([]);

  const frames = defaultResult?.frames ?? [];
  const noRenderFrame = frames.find((f) => f.renderCount === 0);
  expect(noRenderFrame).toBeDefined();
  expect(noRenderFrame?.renderMs).toBe(0);
  for (const f of frames) {
    if (f.renderCount > 1) expect(f.renderMs).toBeGreaterThan(0);
  }
  expect(frames.some((f) => f.frameMs > 0)).toBe(true);

  // Self-verifying half of T1: no doubled frame means the harness misses the doubling condition.
  await scroll(viewport).to({ top: 0 });
  await settle(page, 'the trace starts on a grid at rest', 50);
  await webEval(page, () => {
    window.__kiraGridTuning ??= {};
    window.__kiraGridTuning.chaseQuietMsOverride = 0;
  });
  await webEval(page, () => window.__kiraScrollTrace?.start());
  await wheelFling(page, viewport);
  await settle(page, 'trailing quiet frames let a converging chase clear', 300);
  const zeroResult = await webEval(page, () => window.__kiraScrollTrace?.stop());
  await webEval(page, () => {
    if (window.__kiraGridTuning) window.__kiraGridTuning.chaseQuietMsOverride = undefined;
  });
  expect(zeroResult).not.toBeNull();
  const zeroHistogram = zeroResult?.summary.renderCountHistogram ?? {};
  const hasDoubledFrame = Object.keys(zeroHistogram).some((count) => Number(count) >= 2);
  expect(hasDoubledFrame).toBe(true);
});

test('P22 iter2-pacing — tearing down the grid with a catch-up render still armed', {
  tag: '@web',
}, async ({ relaunch }) => {
  test.setTimeout(60_000);
  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });

  const pageErrors: string[] = [];
  page.on('pageerror', (err) => pageErrors.push(String(err)));

  const baselineStyles = await slickStyleTagCount(page);
  expect(baselineStyles).toBe(0);
  const baselineRetention = await webEval(page, () =>
    JSON.stringify((window as unknown as { __kiraRetention: () => unknown }).__kiraRetention()),
  );
  const baselineBytes = await webEval(page, () =>
    (window as unknown as { __kiraRetainedBytes: () => number }).__kiraRetainedBytes(),
  );

  await connectAndOpenSpikeGrid(page);
  expect(await slickStyleTagCount(page)).toBe(0);
  await webEval(page, () => {
    window.__kiraGridTuning ??= {};
    window.__kiraGridTuning.chaseQuietMsOverride = 300;
  });
  const { height } = await scroll(rightViewport(page)).read();
  await scroll(rightViewport(page)).to({ top: height });
  await settle(page, 'the catch-up render must still be armed at teardown', 30);

  await page.locator('[data-testid="tab"][data-active="true"] [data-testid="tab-close"]').click();
  await expect(page.locator('[data-testid="tab"]')).toHaveCount(0);
  // Past the 300ms quiet window an uncancelled callback would render against the torn-down grid.
  await settle(
    page,
    'past the quiet window an uncancelled callback would render against the torn-down grid',
    500,
  );

  expect(pageErrors).toEqual([]);
  await expect(page.locator(part('grid-viewport'))).toHaveCount(0);
  expect(await slickStyleTagCount(page)).toBe(baselineStyles);
  const closedRetention = await webEval(page, () =>
    JSON.stringify((window as unknown as { __kiraRetention: () => unknown }).__kiraRetention()),
  );
  expect(closedRetention).toBe(baselineRetention);
  const closedBytes = await webEval(page, () =>
    (window as unknown as { __kiraRetainedBytes: () => number }).__kiraRetainedBytes(),
  );
  expect(closedBytes).toBe(baselineBytes);
});

test('P22 postscript — a scroll event anywhere in the document after grid teardown never throws', {
  tag: '@web',
}, async ({ relaunch }) => {
  test.setTimeout(60_000);
  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  const pageErrors: string[] = [];
  page.on('pageerror', (err) => pageErrors.push(String(err)));

  await connectAndOpenSpikeGrid(page);
  await scroll(rightViewport(page)).to({ top: 500, left: 300 });
  await settleFrames(page);

  await page.locator('[data-testid="tab"][data-active="true"] [data-testid="tab-close"]').click();
  await expect(page.locator('[data-testid="tab"]')).toHaveCount(0);
  await expect(page.locator(part('grid-viewport'))).toHaveCount(0);

  // Document-level scroll plus a bubbled one from an unrelated scroller: the two ways the listener
  // runs.
  await webEval(page, () => {
    document.dispatchEvent(new Event('scroll'));
    document
      .querySelector('[data-testid="tree"]')
      ?.dispatchEvent(new Event('scroll', { bubbles: true }));
  });
  await settleFrames(page);

  expect(pageErrors).toEqual([]);
});

test('P22 postscript follow-up — grid teardown actually removes the document scroll listener, not just avoids throwing', {
  tag: '@web',
}, async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });

  await webEval(page, () => {
    const w = window as unknown as { __kiraScrollListenerNet: () => number };
    let net = 0;
    w.__kiraScrollListenerNet = () => net;
    const isCapture = (options: boolean | AddEventListenerOptions | undefined) =>
      options === true || (typeof options === 'object' && options?.capture === true);
    const originalAdd = document.addEventListener.bind(document);
    const originalRemove = document.removeEventListener.bind(document);
    document.addEventListener = ((type: string, listener: unknown, options?: unknown) => {
      if (type === 'scroll' && isCapture(options as boolean | AddEventListenerOptions | undefined))
        net++;
      return originalAdd(type, listener as EventListenerOrEventListenerObject, options as never);
    }) as typeof document.addEventListener;
    document.removeEventListener = ((type: string, listener: unknown, options?: unknown) => {
      if (type === 'scroll' && isCapture(options as boolean | AddEventListenerOptions | undefined))
        net--;
      return originalRemove(type, listener as EventListenerOrEventListenerObject, options as never);
    }) as typeof document.removeEventListener;
  });

  const netListeners = () =>
    webEval(page, () =>
      (window as unknown as { __kiraScrollListenerNet: () => number }).__kiraScrollListenerNet(),
    );

  expect(await netListeners()).toBe(0);

  await connectAndOpenSpikeGrid(page);
  expect(await netListeners()).toBe(1);

  await page.locator('[data-testid="tab"][data-active="true"] [data-testid="tab-close"]').click();
  await expect(page.locator('[data-testid="tab"]')).toHaveCount(0);
  expect(await netListeners()).toBe(0);
});

/**
 * In-page scroll steps spaced past the chase's quiet window, so each chase can land beside the next
 * step's scroll event whatever the host load. CDP wheel ticks arrive at load-dependent gaps, so a
 * doubled frame is not guaranteed through them.
 */
async function pacedScroll(
  viewport: ReturnType<typeof rightViewport>,
  steps = 40,
  deltaY = 300,
  gapMs = 30,
): Promise<void> {
  await webEval(
    viewport,
    async (el, [n, dy, gap]) => {
      for (let i = 0; i < n; i++) {
        el.scrollTop += dy;
        await new Promise((resolve) => setTimeout(resolve, gap));
      }
    },
    [steps, deltaY, gapMs] as const,
  );
}

async function flingFromRest(
  page: import('@workbench/testing/ui/driver/api').UiPage,
  viewport: ReturnType<typeof rightViewport>,
): Promise<void> {
  // Past the sampler's 150ms at-rest threshold, so each burst starts from rest.
  await settle(page, 'past the sampler at-rest threshold, so the burst starts from rest', 500);
  // deltaY small on purpose: the sampler discards deltas above 800px per frame as a jump, and CDP
  // wheel ticks stack.
  await wheelFling(page, viewport, 40, 60);
}

async function jumpFromRest(
  page: import('@workbench/testing/ui/driver/api').UiPage,
  viewport: ReturnType<typeof rightViewport>,
): Promise<void> {
  await settle(page, 'past the chase quiet window, so the jump starts from rest', 400);
  await webEval(
    viewport,
    (el) =>
      new Promise<void>((resolve) => {
        el.scrollTop += 120;
        requestAnimationFrame(() => requestAnimationFrame(() => resolve()));
      }),
  );
}

/**
 * Frames rendered at plausible fling speed yet fed zero velocity to the runway; the 800px guard
 * excludes stacked-wheel jumps.
 */
function staleRunwayFrames(
  frames: NonNullable<ReturnType<NonNullable<Window['__kiraScrollTrace']>['stop']>>['frames'],
): number {
  return frames.filter(
    (f) => f.renderCount > 0 && f.pxPerFrame > 0 && f.pxPerFrame <= 800 && f.runwayVelocity === 0,
  ).length;
}

test('P22 iter2-onset — a fresh gesture sizes its runway from that gesture, not from before it', {
  tag: '@web',
}, async ({ relaunch }) => {
  test.setTimeout(120_000);
  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndOpenSpikeGrid(page);
  const viewport = rightViewport(page);

  await scroll(viewport).to({ top: 0 });
  await webEval(page, () => window.__kiraScrollTrace?.start());
  for (let burst = 0; burst < 3; burst++) await flingFromRest(page, viewport);
  for (let burst = 0; burst < 3; burst++) await jumpFromRest(page, viewport);
  // Same input as the self-check below, so the doubled-frame assertion guards what it validates.
  await pacedScroll(viewport);
  await settle(page, 'trailing quiet frames let a converging chase clear', 300);
  const fixed = await webEval(page, () => window.__kiraScrollTrace?.stop());
  expect(fixed).not.toBeNull();
  const fixedFrames = fixed?.frames ?? [];
  expect(fixed?.summary.runwayVelocity.max ?? 0).toBeGreaterThan(0);
  expect(staleRunwayFrames(fixedFrames)).toBe(0);

  expect(doubledFramesDuringScroll(fixedFrames)).toEqual([]);

  // Self-verifying half of (a): no stale-velocity frame pre-fix means the harness misses the
  // condition.
  await scroll(viewport).to({ top: 0 });
  await webEval(page, () => {
    window.__kiraGridTuning ??= {};
    window.__kiraGridTuning.freshVelocitySampleOverride = false;
  });
  await webEval(page, () => window.__kiraScrollTrace?.start());
  for (let burst = 0; burst < 3; burst++) await jumpFromRest(page, viewport);
  await settle(page, 'trailing quiet frames let a converging chase clear', 300);
  const preFix = await webEval(page, () => window.__kiraScrollTrace?.stop());
  await webEval(page, () => {
    if (window.__kiraGridTuning) window.__kiraGridTuning.freshVelocitySampleOverride = undefined;
  });
  expect(preFix).not.toBeNull();
  expect(staleRunwayFrames(preFix?.frames ?? [])).toBe(3);

  // Without it (b) passes on a gate that holds by accident.
  await scroll(viewport).to({ top: 0 });
  await settle(page, 'the trace starts on a grid at rest', 50);
  await webEval(page, () => {
    window.__kiraGridTuning ??= {};
    window.__kiraGridTuning.chaseFrameGateOverride = false;
  });
  await webEval(page, () => window.__kiraScrollTrace?.start());
  await pacedScroll(viewport);
  await settle(page, 'trailing quiet frames let a converging chase clear', 300);
  const msGateOnly = await webEval(page, () => window.__kiraScrollTrace?.stop());
  await webEval(page, () => {
    if (window.__kiraGridTuning) window.__kiraGridTuning.chaseFrameGateOverride = undefined;
  });
  expect(msGateOnly).not.toBeNull();
  const msGateHistogram = msGateOnly?.summary.renderCountHistogram ?? {};
  expect(Object.keys(msGateHistogram).some((count) => Number(count) >= 2)).toBe(true);
});

// Bypass (`rt().selection` plus `.kira-select-all` host class) because the model path cost 80-130
// ms against the 150 ms gate.
test('P22 Pass B C6 — select-all completes within the 150ms sandbox gate, wide and tall', {
  tag: '@web',
}, async ({ relaunch }) => {
  test.setTimeout(60_000);

  const { window: wide } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndOpenSpikeGrid(wide);
  const wideElapsedMs = await webEval(wide, () => {
    const corner = document.querySelector<HTMLElement>('[data-testid="grid-select-all"]');
    if (!corner) throw new Error('select-all corner not found');
    const start = performance.now();
    corner.click();
    return performance.now() - start;
  });
  expect(wideElapsedMs).toBeLessThan(150);
  await expect(wide.locator(`${part('grid-select-all-active')}`)).toHaveCount(1);

  const BIG_CONNECTION_ID = 'conn-slick-selectall-big';
  const BIG_CONNECTION_SUMMARY = postgresConnectionSummary(
    BIG_CONNECTION_ID,
    'Select All Big DB',
    'amber',
  );
  const bigControl: ControlSnapshot[] = [
    ...newConnectionControl(postgresCreateArgs('Select All Big DB'), BIG_CONNECTION_SUMMARY),
    ...bigRowsFixture(BIG_CONNECTION_ID).control,
  ];
  const bigPort: PortSnapshot[] = [
    ...bigRowsFixture(BIG_CONNECTION_ID).port, // pageSize=100 — the tab's own initial load
    bigRowsHugePage(BIG_CONNECTION_ID), // pageSize=10000 — page-size-10000's own request
  ];

  const { window: tall } = await relaunch({ control: bigControl, stream: bigPort });
  await connectAndExpand(tall, 'Select All Big DB');
  const bigRowsRow = await findRow(tall, BIG_ROWS_PATH);
  await bigRowsRow.dblclick();
  await expect(tall.locator(`[data-testid="data-grid"] ${part('grid-cell')}`)).not.toHaveCount(0);
  await tall.click('[data-testid="page-size-10000"]');
  await expect
    .poll(async () => tall.locator(`[data-testid="data-grid"] ${part('grid-cell')}`).count(), {
      timeout: 15_000,
    })
    .toBeGreaterThan(0);

  const tallElapsedMs = await webEval(tall, () => {
    const corner = document.querySelector<HTMLElement>('[data-testid="grid-select-all"]');
    if (!corner) throw new Error('select-all corner not found');
    const start = performance.now();
    corner.click();
    return performance.now() - start;
  });
  expect(tallElapsedMs).toBeLessThan(150);
  await expect(tall.locator(`${part('grid-select-all-active')}`)).toHaveCount(1);
});

// With a 10 000-match search active, selection change still lands inside the 150ms gate.
/** The 10 000 row page of `big_rows`. */
async function openTallGrid(
  relaunch: Parameters<Parameters<typeof test>[2]>[0]['relaunch'],
): Promise<import('@workbench/testing/ui/driver/api').UiPage> {
  const BIG_CONNECTION_ID = 'conn-slick-search-big';
  const BIG_CONNECTION_SUMMARY = postgresConnectionSummary(
    BIG_CONNECTION_ID,
    'Search Big DB',
    'cyan',
  );
  const bigControl: ControlSnapshot[] = [
    ...newConnectionControl(postgresCreateArgs('Search Big DB'), BIG_CONNECTION_SUMMARY),
    ...bigRowsFixture(BIG_CONNECTION_ID).control,
  ];
  const bigPort: PortSnapshot[] = [
    ...bigRowsFixture(BIG_CONNECTION_ID).port, // pageSize=100 — the tab's own initial load
    bigRowsHugePage(BIG_CONNECTION_ID), // pageSize=10000 — page-size-10000's own request
  ];

  const { window: page } = await relaunch({ control: bigControl, stream: bigPort });
  await connectAndExpand(page, 'Search Big DB');
  const bigRowsRow = await findRow(page, BIG_ROWS_PATH);
  await bigRowsRow.dblclick();
  await expect(page.locator(`[data-testid="data-grid"] ${part('grid-cell')}`)).not.toHaveCount(0);
  await page.click('[data-testid="page-size-10000"]');
  await expect
    .poll(async () => page.locator(`[data-testid="data-grid"] ${part('grid-cell')}`).count(), {
      timeout: 15_000,
    })
    .toBeGreaterThan(0);
  return page;
}

/** A 10 000 row page with one search match per row. */
async function openTenThousandMatches(
  relaunch: Parameters<Parameters<typeof test>[2]>[0]['relaunch'],
): Promise<import('@workbench/testing/ui/driver/api').UiPage> {
  const page = await openTallGrid(relaunch);

  // 10 000 matches, one per row: big_rows `id` is a bare digit string, so a digit-run regex matches
  // `id` once per row, never `hash`.
  await page.click('[data-testid="toolbar-search"]');
  await expect(page.locator('[data-testid="search-bar"]')).toBeVisible();
  await page.click('[data-testid="search-regex"]');
  await page.fill('[data-testid="search-input"]', '^\\d+$');
  await expect(page.locator('[data-testid="search-count"]')).toContainText('of 10,000', {
    timeout: 15_000,
  });
  return page;
}

test('P22 Pass B C12 T7 — select-all stays within the 150ms sandbox gate with 10 000 search matches active', {
  tag: '@web',
}, async ({ relaunch }) => {
  test.setTimeout(60_000);
  const page = await openTenThousandMatches(relaunch);

  const elapsedMs = await webEval(page, () => {
    const corner = document.querySelector<HTMLElement>('[data-testid="grid-select-all"]');
    if (!corner) throw new Error('select-all corner not found');
    const start = performance.now();
    corner.click();
    return performance.now() - start;
  });
  expect(elapsedMs).toBeLessThan(150);
  await expect(page.locator(`${part('grid-select-all-active')}`)).toHaveCount(1);
});

test('select-all works with 10 000 search matches, counted with digit grouping @desktop', async ({
  relaunch,
}) => {
  test.setTimeout(60_000);
  const page = await openTenThousandMatches(relaunch);
  await selectAllWithin(page, 150);
});

async function selectAllWithin(
  page: import('@workbench/testing/ui/driver/api').UiPage,
  budgetMs: number,
): Promise<void> {
  await resetFreezeProbe(page);
  await page.click('[data-testid="grid-select-all"]');
  await expectResponsive(page, 'select-all', budgetMs);
  await expect(page.locator(`${part('grid-select-all-active')}`)).toHaveCount(1);
}

test('select-all completes within 150 ms, wide and tall @desktop', async ({ relaunch }) => {
  test.setTimeout(60_000);
  const { window: wide } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndOpenSpikeGrid(wide);
  await selectAllWithin(wide, 150);
  await selectAllWithin(await openTallGrid(relaunch), 150);
});

// Regression: onSelectAll used the page row count as upper bound, not the filtered display-row
// count.
test('P22 Pass B follow-up — select-all under an active row filter copies only the visible rows', async ({
  relaunch,
}) => {
  const CONNECTION_ID = 'conn-slick-select-all-filter';
  const CONNECTION_SUMMARY = postgresConnectionSummary(
    CONNECTION_ID,
    'Select All Filter DB',
    'magenta',
  );
  const FIXTURE = bigRowsFixture(CONNECTION_ID);

  const CONTROL: ControlSnapshot[] = [
    ...newConnectionControl(postgresCreateArgs('Select All Filter DB'), CONNECTION_SUMMARY),
    ...FIXTURE.control,
  ];

  const { window: page } = await relaunch({ control: CONTROL, stream: FIXTURE.port });
  await installClipboardShim(page);

  await connectAndExpand(page, 'Select All Filter DB');
  const bigRowsRow = await findRow(page, BIG_ROWS_PATH);
  await bigRowsRow.dblclick();
  await expect(page.locator(`[data-testid="data-grid"] ${part('grid-cell')}`)).not.toHaveCount(0);

  await page.click('[data-testid="toolbar-search"]');
  await expect(page.locator('[data-testid="search-bar"]')).toBeVisible();
  await page.click('[data-testid="search-regex"]');
  await page.fill('[data-testid="search-input"]', '^[1-3]$');
  await expect(page.locator('[data-testid="search-count"]')).toContainText('1 of 3');
  await page.click('[data-testid="search-filter-rows"]');
  await expect(page.locator('[data-testid="grid-row"]')).toHaveCount(3);

  // Click a cell first: SlickGrid's keydown listener is bound to its focus sink, and select-all
  // leaves nothing focused.
  await gridCell(page, 1, 'id').click();
  const corner = page.locator('[data-testid="grid-select-all"]');
  await corner.click();
  await expect(page.locator(`${part('grid-select-all-active')}`)).toHaveCount(1);

  // Ctrl+C binds to the focus sink only: refocus it directly, since another cell click collapses
  // the selection.
  await page
    .locator(`${part('grid-focus')}`)
    .first()
    .focus();
  await page.keyboard.press(await primaryChord(page, 'c'));
  const tsv = await clipboard.read(page);
  const lines = tsv.split('\n');
  expect(lines).toHaveLength(3); // not the page row count (~100)
  expect(lines).toEqual([
    '1\tc4ca4238a0b923820dcc509a6f75849b',
    '2\tc81e728d9d4c2f636f067f89cc14862c',
    '3\teccbc87e4b5ce2fe28308fd9f2a7baf3',
  ]);
});

test('P22 Pass B C9 — the pacing invariant holds with N staged insert rows on screen', {
  tag: '@web',
}, async ({ relaunch }) => {
  // Three 60-wheel flings at ~8s each unloaded, ~4x that on a starved runner.
  test.setTimeout(240_000);
  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndOpenSpikeGrid(page);
  const viewport = rightViewport(page);

  async function fling(): Promise<{ doubled: number[]; p95: number }> {
    await scroll(viewport).to({ top: 0 });
    await settle(page, 'the trace starts on a grid at rest', 50);
    await webEval(page, () => window.__kiraScrollTrace?.start());
    await wheelFling(page, viewport);
    await settle(page, 'trailing quiet frames let a converging chase clear', 300);
    const result = await webEval(page, () => window.__kiraScrollTrace?.stop());
    expect(result).not.toBeNull();
    return {
      doubled: doubledFramesDuringScroll(result?.frames ?? []),
      p95: result?.summary.renderMs.p95 ?? 0,
    };
  }

  const before = await fling();
  expect(before.doubled).toEqual([]);

  for (let i = 0; i < 5; i++) {
    await page.click('[data-testid="toolbar-add-row"]');
  }
  await expect(page.locator('[data-testid="grid-row-insert"]')).toHaveCount(5);

  // A CPU-starved run can spike one fling: pass on the first clean of up to three; a real
  // regression fails every attempt.
  let after = await fling();
  for (let attempt = 1; attempt < 3; attempt++) {
    if (after.doubled.length === 0 && after.p95 < before.p95 * 3 + 5) break;
    after = await fling();
  }
  expect(after.doubled).toEqual([]);
  expect(after.p95).toBeLessThan(before.p95 * 3 + 5);
});

// The inserts.length watcher rendered the touched range but never scrolled to it, so a staged
// insert was invisible.
test('P22b D17 — a staged insert row scrolls into view, and a discard does not scroll', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndOpenSpikeGrid(page);
  const viewport = rightViewport(page);

  await scroll(viewport).to({ top: 0 });
  await settleFrames(page);
  await expect(page.locator('[data-testid="grid-row-insert"]')).toHaveCount(0);

  await page.click('[data-testid="toolbar-add-row"]');
  await expect(page.locator('[data-testid="grid-row-insert"]')).toHaveCount(1);
  await expect
    .poll(() =>
      scroll(viewport)
        .read()
        .then((s) => s.top),
    )
    .toBeGreaterThan(0);
  await expect(page.locator('[data-testid="grid-row-insert"]')).toBeVisible();

  await scroll(viewport).to({ top: 0 });
  await settleFrames(page);
  await page.click('[data-testid="toolbar-discard-changes"]');
  await expect(page.locator('[data-testid="grid-row-insert"]')).toHaveCount(0);
  await expect(
    scroll(viewport)
      .read()
      .then((s) => s.top),
  ).resolves.toBe(0);
});

// The gutter is a per-row cell pinned by KiraSlickGrid in the same scroller as the rows.
test('P182 — the gutter moves with the rows in the same task as a scrollTop write and stays pinned when scrolled right', {
  tag: '@web',
}, async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndOpenSpikeGrid(page);
  const viewport = rightViewport(page);
  await expect(gutterCell(page, 0)).toBeVisible();

  const lockstep = await webEval(viewport, (el) => {
    el.scrollTop = 500;
    // No scroll event has run: only one native scroller keeps these equal.
    const rows = [...el.querySelectorAll<HTMLElement>('.grid-canvas .slick-row')];
    const row = rows.find((r) => r.getBoundingClientRect().top > 0) ?? rows[0];
    const gutter = row?.querySelector('.kira-gutter');
    return {
      gutterTop: gutter?.getBoundingClientRect().top ?? Number.NaN,
      rowTop: row?.getBoundingClientRect().top ?? Number.NaN,
    };
  });
  expect(Math.abs(lockstep.gutterTop - lockstep.rowTop)).toBeLessThanOrEqual(1);

  await webEval(viewport, (el) => {
    el.scrollTop = 0;
    el.scrollLeft = 300;
  });
  await settleFrames(page);
  const pinned = await webEval(viewport, (el) => {
    const gutter = el.querySelector('[data-testid="grid-gutter-cell"]');
    if (!gutter) throw new Error('no gutter cell');
    const box = gutter.getBoundingClientRect();
    const top = document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2);
    return {
      gutterLeft: box.left,
      viewportLeft: Element.prototype.getBoundingClientRect.call(el).left,
      hit: top === gutter || gutter.contains(top),
      cornerLeft:
        el.querySelector('.kira-gutter-header')?.getBoundingClientRect().left ?? Number.NaN,
    };
  });
  expect(Math.abs(pinned.gutterLeft - pinned.viewportLeft)).toBeLessThanOrEqual(1);
  expect(pinned.hit).toBe(true);
  expect(Math.abs(pinned.cornerLeft - pinned.viewportLeft)).toBeLessThanOrEqual(1);
});

test('P182 — keyboard navigation past the right edge keeps the active cell clear of the pinned gutter and the edge', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndOpenSpikeGrid(page);
  await expectActiveCellClearsGutter(page);
});

test('P182 — a gutter click or right-click while scrolled right selects the row without scrolling back', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndOpenSpikeGrid(page);
  const viewport = rightViewport(page);
  await expect(gutterCell(page, 3)).toBeVisible();
  await scroll(viewport).to({ left: 300 });
  await expect(page.locator('[data-testid="grid-header-cell"][data-column="col5"]')).toBeVisible();

  await gutterCell(page, 3).click();
  await expect(gridCell(page, 3, 'col5')).toHaveAttribute('data-selected', 'true', {
    timeout: 5_000,
  });
  await expect(
    scroll(viewport)
      .read()
      .then((s) => s.left),
  ).resolves.toBe(300);

  await gutterCell(page, 5).click({ button: 'right' });
  await expect(page.locator('[data-testid="context-menu"]')).toBeVisible();
  await expect(
    scroll(viewport)
      .read()
      .then((s) => s.left),
  ).resolves.toBe(300);
});

test('P182 — the wheel over the gutter scrolls the grid', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndOpenSpikeGrid(page);
  await expectWheelOverGutterScrolls(page);
});
test('P22 Pass B C11 T9 — the nav button is always visible per nav cell, positioned left, absent off a nav column', async ({
  relaunch,
}) => {
  const CONNECTION_ID = 'conn-slick-navbtn';
  const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Nav Button DB', 'grey');
  const control: ControlSnapshot[] = [
    ...newConnectionControl(postgresCreateArgs('Nav Button DB'), CONNECTION_SUMMARY),
    ...orderItemsFixture(CONNECTION_ID).control,
  ];
  const { window: page } = await relaunch({
    control,
    stream: orderItemsFixture(CONNECTION_ID).port,
  });
  await connectAndExpand(page, 'Nav Button DB');
  const row = await findRow(page, ORDER_ITEMS_PATH);
  await row.dblclick();
  await expect(page.locator('[data-testid="data-grid"]')).toBeVisible();
  await expect(
    page.locator('[data-testid="grid-header-cell"][data-column="product_id"]'),
  ).toBeVisible();

  // Nav button is always visible on nav-eligible cells, never hover-gated, and overlays the cell
  // text.

  await expect(cellNavButton(page, 0, 'product_id')).toHaveCount(1);
  await expect(cellNavButton(page, 0, 'order_id')).toHaveCount(1);
  await expect(cellNavButton(page, 0, 'quantity')).toHaveCount(0);
  const quantityButtons = gridCell(page, 0, 'quantity').locator('[data-testid="cell-nav-button"]');
  await expect(quantityButtons).toHaveCount(0);

  await expect(cellNavButton(page, 0, 'product_id')).toHaveAttribute('data-nav-kind', 'fk');
  const cellBox = await gridCell(page, 0, 'product_id').boundingBox();
  const btnBox = await cellNavButton(page, 0, 'product_id').boundingBox();
  if (!cellBox || !btnBox) throw new Error('missing bounding box');
  expect(btnBox.x - cellBox.x).toBeGreaterThanOrEqual(0);
  expect(btnBox.x - cellBox.x).toBeLessThanOrEqual(24);

  await expect(cellNavButton(page, 0, 'order_id')).toHaveAttribute('data-nav-kind', 'fk');
  const bothPresent = await Promise.all([
    cellNavButton(page, 0, 'product_id').isVisible(),
    cellNavButton(page, 0, 'order_id').isVisible(),
  ]);
  expect(bothPresent).toEqual([true, true]);
});

test('P22 postscript — PK/FK header badge and select-zone survive a tab switch, not just a fresh open', async ({
  relaunch,
}) => {
  const CONNECTION_ID = 'conn-slick-switchback';
  const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Switchback DB', 'cyan');
  const control: ControlSnapshot[] = [
    ...newConnectionControl(postgresCreateArgs('Switchback DB'), CONNECTION_SUMMARY),
    ...orderItemsFixture(CONNECTION_ID).control,
  ];
  const { window: page } = await relaunch({
    control,
    stream: orderItemsFixture(CONNECTION_ID).port,
  });
  await connectAndExpand(page, 'Switchback DB');
  const row = await findRow(page, ORDER_ITEMS_PATH);
  await row.dblclick();
  const firstTabId = (await page
    .locator('[data-testid="tab"][data-active="true"]')
    .getAttribute('data-tab-id')) as string;
  const productHeader = page.locator('[data-testid="grid-header-cell"][data-column="product_id"]');
  await expect(productHeader).toBeVisible();
  await expect(productHeader.locator(`${part('grid-header-key-fk')}`)).toHaveCount(1);
  await expect(productHeader.locator('[data-testid="grid-header-select"]')).toHaveCount(1);

  await openRowMenu(page, ORDER_ITEMS_PATH);
  await page.click('[data-testid="menu-item-open-data-new-tab"]');
  await expect(
    page.locator('[data-testid="grid-header-cell"][data-column="product_id"]'),
  ).toBeVisible();
  const secondTabId = (await page
    .locator('[data-testid="tab"][data-active="true"]')
    .getAttribute('data-tab-id')) as string;
  expect(secondTabId).not.toBe(firstTabId);

  await page.locator(`[data-testid="tab"][data-tab-id="${firstTabId}"]`).click();
  await expect(productHeader).toBeVisible();
  await expect(productHeader.locator(`${part('grid-header-key-fk')}`)).toHaveCount(1);
  await expect(productHeader.locator('[data-testid="grid-header-select"]')).toHaveCount(1);
  await expect(cellNavButton(page, 0, 'product_id')).toHaveCount(1);
});

test('P22 Pass B follow-up — a column-resize drag does not force a full grid rebuild (finding 5)', {
  tag: '@web',
}, async ({ relaunch }) => {
  const CONNECTION_ID = 'conn-slick-resize-echo';
  const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Resize Echo DB', 'cyan');
  const control: ControlSnapshot[] = [
    ...newConnectionControl(postgresCreateArgs('Resize Echo DB'), CONNECTION_SUMMARY),
    ...orderItemsFixture(CONNECTION_ID).control,
  ];
  const { window: page } = await relaunch({
    control,
    stream: orderItemsFixture(CONNECTION_ID).port,
  });
  await connectAndExpand(page, 'Resize Echo DB');
  const row = await findRow(page, ORDER_ITEMS_PATH);
  await row.dblclick();

  const header = page.locator('[data-testid="grid-header-cell"][data-column="quantity"]');
  await expect(header).toBeVisible();
  const handle = header.locator(part('grid-resize-handle'));
  await expect(handle).toHaveCount(1);

  let lastWidth = -1;
  await expect
    .poll(
      async () => {
        const w = await header.boundingBox().then((b) => b?.width ?? Number.NaN);
        const settled = w === lastWidth;
        lastWidth = w;
        return settled;
      },
      { intervals: [150] },
    )
    .toBe(true);
  await webEval(header, (el) => el.setAttribute('data-rebuild-probe', '1'));
  const widthBefore = await header.boundingBox().then((b) => b?.width ?? Number.NaN);

  const box = await handle.boundingBox();
  if (!box) throw new Error('resize handle has no bounding box');
  await dragFrom(page, box, 60);

  await expect
    .poll(() => header.boundingBox().then((b) => b?.width ?? Number.NaN))
    .toBeGreaterThan(widthBefore + 30);

  await settle(
    page,
    'nothing may happen: a full rebuild would replace the header within this window',
    200,
  );
  await expect(
    page.locator(
      '[data-testid="grid-header-cell"][data-column="quantity"][data-rebuild-probe="1"]',
    ),
  ).toHaveCount(1);
});

test('a column-resize drag keeps the scroll, the selection and the open editor @desktop', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndOpenSpikeGrid(page);
  const viewport = rightViewport(page);
  await scroll(viewport).to({ top: 600, left: 300 });
  await settleFrames(page);
  const header = headerCell(page, 'col3');
  await expect(header).toBeVisible();
  const picked = gridCell(page, 30, 'col3');
  await picked.click();
  await expect(picked).toHaveAttribute('data-selected', 'true');
  const value = await picked.innerText();
  const editor = page.locator('[data-testid="cell-editor"]');
  await expect(editor).toContainText(value);
  const before = await scroll(viewport).read();
  const widthBefore = (await header.boundingBox())!.width;

  const box = (await header.locator(part('grid-resize-handle')).boundingBox())!;
  await dragFrom(page, box, 60);

  await expect
    .poll(async () => (await header.boundingBox())!.width)
    .toBeGreaterThan(widthBefore + 30);
  const after = await scroll(viewport).read();
  expect([after.left, after.top]).toEqual([before.left, before.top]);
  await expect(picked).toHaveAttribute('data-selected', 'true');
  await expect(picked).toHaveText(value);
  await expect(editor).toContainText(value);
});

test('a column min width fits its header, and no edge scrolls past its end @desktop', async ({
  relaunch,
}) => {
  const CONNECTION_ID = 'conn-slick-header-floor';
  const { window: page } = await relaunch({
    control: [
      ...newConnectionControl(
        postgresCreateArgs('Header Floor DB'),
        postgresConnectionSummary(CONNECTION_ID, 'Header Floor DB', 'amber'),
      ),
      ...orderItemsFixture(CONNECTION_ID).control,
    ],
    stream: orderItemsFixture(CONNECTION_ID).port,
  });
  await connectAndExpand(page, 'Header Floor DB');
  await (await findRow(page, ORDER_ITEMS_PATH)).dblclick();

  const header = headerCell(page, 'product_id');
  await expect(header).toContainText('FK');
  const nameEl = header.locator(part('grid-column-name'));
  const notEllipsised = () => fitsItsBox(nameEl);
  await expect.poll(notEllipsised).toBe(true);
  const width = async () => (await header.boundingBox())!.width;
  const dragHandle = async (by: number) => {
    const box = (await header.locator(part('grid-resize-handle')).boundingBox())!;
    await dragFrom(page, box, by);
  };
  const first = await width();
  await dragHandle(100);
  await expect.poll(width).toBeGreaterThan(first + 50);
  await dragHandle(-500);
  await expect.poll(width).toBeLessThanOrEqual(first);
  await expect.poll(notEllipsised).toBe(true);

  // A table that fits has nowhere to go.
  const fitting = await scroll(gridScroller(page)).read();
  expect(fitting.height - fitting.clientHeight).toBeLessThanOrEqual(0);
  const fittingBox = (await gridScroller(page).boundingBox())!;
  await page.mouse.move(fittingBox.x + fittingBox.width / 2, fittingBox.y + fittingBox.height / 2);
  await page.mouse.wheel(0, 400);
  await page.mouse.wheel(0, -400);
  expect((await scroll(gridScroller(page)).read()).top).toBe(0);

  const { window: wide } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndOpenSpikeGrid(wide);
  const viewport = rightViewport(wide);
  const at = (await viewport.boundingBox())!;
  await wide.mouse.move(at.x + at.width / 2, at.y + at.height / 2);
  const offsets = async () => {
    const { left, top } = await scroll(viewport).read();
    return [left, top];
  };
  await wide.mouse.wheel(0, -400);
  await wide.mouse.wheel(-400, 0);
  await expect.poll(offsets).toEqual([0, 0]);
  await wide.mouse.wheel(10_000_000, 0);
  await wide.mouse.wheel(0, 10_000_000);
  const end = await offsets();
  expect(end[0]).toBeGreaterThan(1000);
  expect(end[1]).toBeGreaterThan(1000);
  await wide.mouse.wheel(400, 0);
  await wide.mouse.wheel(0, 400);
  await expect.poll(offsets).toEqual(end);
});

test('P195 — a reload with very different data keeps the settled column widths', async ({
  relaunch,
}) => {
  const CONNECTION_ID = 'conn-slick-settled-widths';
  const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Settled Widths DB', 'cyan');
  const fixture = orderItemsFixture(CONNECTION_ID);
  // The 1k page has same-column rows ~100x wider than the opening 100-row page.
  const wide = fixture.port.find(
    (snap) => (snap.payload as { pageSize: number }).pageSize === 1000,
  );
  if (!wide) throw new Error('fixture has no 1000-row read');
  const widePage = (wide.response as { page: { rows: (string | null)[][] } }).page;
  widePage.rows = widePage.rows.map((r) => r.map((v) => `${v}-${'w'.repeat(120)}`));
  const control: ControlSnapshot[] = [
    ...newConnectionControl(postgresCreateArgs('Settled Widths DB'), CONNECTION_SUMMARY),
    ...fixture.control,
  ];
  const { window: page } = await relaunch({ control, stream: fixture.port });
  await connectAndExpand(page, 'Settled Widths DB');
  const row = await findRow(page, ORDER_ITEMS_PATH);
  await row.dblclick();

  const header = page.locator('[data-testid="grid-header-cell"][data-column="product_id"]');
  // Table metadata arrives after the first rows and rebuilds the headers with their key badges; a
  // width read before that comes from the replaced node.
  await expect(header).toContainText('FK');
  const widthBefore = await header.boundingBox().then((b) => b?.width ?? Number.NaN);

  await page.click('[data-testid="page-size-1000"]');
  await expect(page.locator('[data-testid="data-grid"]')).toContainText('www');
  const widthAfter = await header.boundingBox().then((b) => b?.width ?? Number.NaN);

  expect(widthAfter).toBe(widthBefore);
});

test('P22 Pass B follow-up — the cell selection highlight tracks its row through a filter change, and Delete still targets it (finding 1)', async ({
  relaunch,
}) => {
  const CONNECTION_ID = 'conn-slick-select-highlight-filter';
  const CONNECTION_SUMMARY = postgresConnectionSummary(
    CONNECTION_ID,
    'Select Highlight Filter DB',
    'blue',
  );
  const FIXTURE = bigRowsFixture(CONNECTION_ID);

  const CONTROL: ControlSnapshot[] = [
    ...newConnectionControl(postgresCreateArgs('Select Highlight Filter DB'), CONNECTION_SUMMARY),
    ...FIXTURE.control,
  ];

  const { window: page } = await relaunch({ control: CONTROL, stream: FIXTURE.port });
  // Deletes rows; a plain Delete on cells sets NULL.
  const DELETE_KEY = 'Meta+Backspace';

  await connectAndExpand(page, 'Select Highlight Filter DB');
  const bigRowsRow = await findRow(page, BIG_ROWS_PATH);
  await bigRowsRow.dblclick();
  await expect(page.locator(`[data-testid="data-grid"] ${part('grid-cell')}`)).not.toHaveCount(0);

  await gridCell(page, 1, 'id').click();
  await expect(gridCell(page, 1, 'id')).toHaveAttribute('data-selected', 'true');

  // Filter to ids 2/4: id=4 renders at display position 1, where a stale position-keyed highlight
  // would point.
  await page.click('[data-testid="toolbar-search"]');
  await expect(page.locator('[data-testid="search-bar"]')).toBeVisible();
  await page.click('[data-testid="search-regex"]');
  await page.fill('[data-testid="search-input"]', '^[24]$');
  await expect(page.locator('[data-testid="search-count"]')).toContainText('of 2');
  await page.click('[data-testid="search-filter-rows"]');
  await expect(page.locator('[data-testid="grid-row"]')).toHaveCount(2);

  await expect(gridCell(page, 1, 'id')).toHaveAttribute('data-selected', 'true');
  await expect(gridCell(page, 3, 'id')).not.toHaveAttribute('data-selected', 'true');

  await page
    .locator(`${part('grid-focus')}`)
    .first()
    .focus();
  await page.keyboard.press(DELETE_KEY);
  await expect(gridRow(page, 1)).toHaveAttribute('data-pending', 'deleted');
  await expect(gridRow(page, 3)).not.toHaveAttribute('data-pending', 'deleted');
});

test('P22 Pass B follow-up — a range selection under an active filter only copies/deletes the visible rows in its span (finding 3)', async ({
  relaunch,
}) => {
  const CONNECTION_ID = 'conn-slick-range-filter-span';
  const CONNECTION_SUMMARY = postgresConnectionSummary(
    CONNECTION_ID,
    'Range Filter Span DB',
    'grey',
  );
  const FIXTURE = bigRowsFixture(CONNECTION_ID);

  const CONTROL: ControlSnapshot[] = [
    ...newConnectionControl(postgresCreateArgs('Range Filter Span DB'), CONNECTION_SUMMARY),
    ...FIXTURE.control,
  ];

  const { window: page } = await relaunch({ control: CONTROL, stream: FIXTURE.port });
  await installClipboardShim(page);
  // Deletes rows; a plain Delete on cells sets NULL.
  const DELETE_KEY = 'Meta+Backspace';

  await connectAndExpand(page, 'Range Filter Span DB');
  const bigRowsRow = await findRow(page, BIG_ROWS_PATH);
  await bigRowsRow.dblclick();
  await expect(page.locator(`[data-testid="data-grid"] ${part('grid-cell')}`)).not.toHaveCount(0);

  // Filter to ids 1/2/3/90: a contiguous run plus a far outlier, so a shift-click spans 86 hidden
  // page rows.
  await page.click('[data-testid="toolbar-search"]');
  await expect(page.locator('[data-testid="search-bar"]')).toBeVisible();
  await page.click('[data-testid="search-regex"]');
  await page.fill('[data-testid="search-input"]', '^([1-3]|90)$');
  await expect(page.locator('[data-testid="search-count"]')).toContainText('of 4');
  await page.click('[data-testid="search-filter-rows"]');
  await expect(page.locator('[data-testid="grid-row"]')).toHaveCount(4);

  // Shift-click id=1 to id=90: `range` selection spans every filtered-out row between.
  await gridCell(page, 0, 'id').click();
  await gridCell(page, 89, 'id').click({ modifiers: ['Shift'] });
  await expect.poll(() => page.locator(part('grid-cell-selected')).count()).toBeGreaterThan(0);

  await page
    .locator(`${part('grid-focus')}`)
    .first()
    .focus();
  await page.keyboard.press(await primaryChord(page, 'c'));
  const tsv = await clipboard.read(page);
  expect(tsv.split('\n')).toEqual(['1', '2', '3', '90']);

  await page.keyboard.press(DELETE_KEY);
  for (const row of [0, 1, 2, 89]) {
    await expect(gridRow(page, row)).toHaveAttribute('data-pending', 'deleted');
  }
  await expect(page.locator('[data-testid="pending-count-chip"]')).toHaveText('4 rows pending');
});

test('P16 D3/D4 — a column min-width knows what its header renders, and overscroll agrees on all four edges', {
  tag: '@web',
}, async ({ relaunch }) => {
  const CONNECTION_ID = 'conn-slick-header-chrome';
  const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Header Chrome DB', 'amber');
  const control: ControlSnapshot[] = [
    ...newConnectionControl(postgresCreateArgs('Header Chrome DB'), CONNECTION_SUMMARY),
    ...orderItemsFixture(CONNECTION_ID).control,
  ];
  const { window: page } = await relaunch({
    control,
    stream: orderItemsFixture(CONNECTION_ID).port,
  });
  await connectAndExpand(page, 'Header Chrome DB');
  const row = await findRow(page, ORDER_ITEMS_PATH);
  await row.dblclick();

  const header = page.locator('[data-testid="grid-header-cell"][data-column="product_id"]');
  await expect(header).toBeVisible();
  const nameEl = header.locator(part('grid-column-name'));
  const notEllipsised = () => fitsItsBox(nameEl);

  // Measured, not screenshotted: the header text is not ellipsised at rest.
  await expect.poll(notEllipsised).toBe(true);

  const handle = header.locator(part('grid-resize-handle'));
  const box = await handle.boundingBox();
  if (!box) throw new Error('resize handle has no bounding box');
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width / 2 - 500, box.y + box.height / 2, { steps: 10 });
  await page.mouse.up();
  await expect.poll(notEllipsised).toBe(true);

  const viewportCount = await page.locator(part('grid-viewport')).count();
  expect(viewportCount).toBeGreaterThan(0);
  const behaviors = await Promise.all(
    (await page.locator(part('grid-viewport')).all()).map((el) => style(el, 'overscroll-behavior')),
  );
  for (const b of behaviors) expect(b).toBe('none');

  const scroller = gridScroller(page);
  await expect.poll(async () => (await scroll(scroller).read()).top).toBe(0);
  const scrollerBox = await scroller.boundingBox();
  if (!scrollerBox) throw new Error('grid scroller has no bounding box');
  await page.mouse.move(
    scrollerBox.x + scrollerBox.width / 2,
    scrollerBox.y + scrollerBox.height / 2,
  );
  await page.mouse.wheel(0, -400);
  await expect.poll(async () => (await scroll(scroller).read()).top).toBe(0);

  // The in-viewport header must not add spurious vertical scroll to a table that fits.
  const { height, clientHeight } = await scroll(scroller).read();
  const fits = height - clientHeight;
  expect(fits).toBe(0);
});

// slickgrid 6 renders horizontally only after 0.8 viewport widths; KiraSlickGrid from 20 px
// (overscan clamped to OVERSCAN_PX).
test('P801 — a horizontal scroll past the column overscan leaves no visible header column without body cells', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndOpenSpikeGrid(page);
  const viewport = rightViewport(page);
  for (const step of [600, 600, 600]) {
    const { left } = await scroll(viewport).read();
    await scroll(viewport).to({ left: left + step });
    await settleFrames(page);
    await settleFrames(page);
    const vp = await viewport.boundingBox();
    if (!vp) throw new Error('grid viewport has no bounding box');
    const row = viewport.locator('[data-testid="grid-row"]').first();
    const missing: string[] = [];
    for (const header of await viewport.locator('[data-testid="grid-header-cell"]').all()) {
      const box = await header.boundingBox();
      if (!box) throw new Error('header cell has no bounding box');
      if (box.x + box.width <= vp.x || box.x >= vp.x + vp.width) continue;
      const column = (await header.getAttribute('data-column')) ?? '';
      const cell = row.locator(`[data-testid="grid-cell"][data-column="${column}"]`);
      if ((await cell.count()) === 0) missing.push(column);
    }
    expect(missing).toEqual([]);
  }
  expect(
    await scroll(viewport)
      .read()
      .then((s) => s.left),
  ).toBeGreaterThan(1000);
});

// The scrolling header is a sticky child of the same scroller as the rows.
test('P182 — header columns move with the body in the same task as a scrollLeft write, with no JS sync', {
  tag: '@web',
}, async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndOpenSpikeGrid(page);
  await expect(headerCell(page, 'col5')).toBeVisible();
  const viewport = rightViewport(page);
  const offsets = await webEval(viewport, (el) => {
    const left = (node: Element | null): number => node?.getBoundingClientRect().left ?? Number.NaN;
    const header = el.querySelector('[data-testid="grid-header-cell"][data-column="col5"]');
    const cell = el.querySelector(
      '[data-testid="grid-row"][data-row="0"] [data-testid="grid-cell"][data-column="col5"]',
    );
    const before = left(header) - left(cell);
    el.scrollLeft = 300;
    // No scroll event has run yet: only native scrolling of one scroller keeps them equal.
    return { before, after: left(header) - left(cell), scrollLeft: el.scrollLeft };
  });
  expect(offsets.scrollLeft).toBe(300);
  expect(Math.abs(offsets.before)).toBeLessThanOrEqual(1);
  expect(Math.abs(offsets.after)).toBeLessThanOrEqual(1);
});

test('P182 — the last row is reachable by keyboard and by native scroll, and a short table does not scroll', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndOpenSpikeGrid(page);
  const viewport = rightViewport(page);

  await gridCell(page, 0, 'id').click();
  await page.keyboard.press('Control+End');
  const lastRow = gridRow(page, ROW_COUNT - 1);
  await expect(lastRow).toBeVisible();
  const vpBox = await viewport.boundingBox();
  if (!vpBox) throw new Error('grid viewport has no bounding box');
  const band = { bottom: vpBox.y + (await scroll(viewport).read()).clientHeight };
  const rowBox = await lastRow.boundingBox();
  if (!rowBox) throw new Error('last row has no bounding box');
  expect(rowBox.y + rowBox.height).toBeLessThanOrEqual(band.bottom + 1);

  const { height } = await scroll(viewport).read();
  await scroll(viewport).to({ top: height });
  await settle(page, 'two frames pass before the scroll position is read back');
  const state = await scroll(viewport).read();
  const end = { scrollTop: state.top, max: state.height - state.clientHeight };
  expect(Math.abs(end.scrollTop - end.max)).toBeLessThanOrEqual(1);
});

test('P848 — fast vertical scroll keeps the viewport covered and the gutter pinned without sticky', {
  tag: '@web',
}, async ({ relaunch, consoleErrors }) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndOpenSpikeGrid(page);
  const viewport = rightViewport(page);
  await expect(gutterCell(page, 0)).toBeVisible();

  // Per step size (sync-render and throttle paths): frames until mounted rows cover the band.
  const worstFrames = await webEval(viewport, async (el) => {
    const nextFrame = () => new Promise<void>((r) => requestAnimationFrame(() => r()));
    const header = el.querySelector<HTMLElement>('.kira-sticky-header')?.offsetHeight ?? 0;
    const covered = (): boolean => {
      let top = Number.POSITIVE_INFINITY;
      let bottom = Number.NEGATIVE_INFINITY;
      for (const row of el.querySelectorAll<HTMLElement>('.grid-canvas .slick-row')) {
        const y = Number(/translateY\((-?[\d.]+)px\)/.exec(row.style.transform)?.[1] ?? 0);
        top = Math.min(top, y);
        bottom = Math.max(bottom, y + row.offsetHeight);
      }
      return top <= el.scrollTop && bottom >= el.scrollTop + el.clientHeight - header;
    };
    let worst = 0;
    for (const step of [600, 2000]) {
      el.scrollTop = 0;
      await nextFrame();
      for (let i = 0; i < 25; i++) {
        el.scrollTop += step;
        await nextFrame();
        let frames = 0;
        while (!covered() && frames < 10) {
          await nextFrame();
          frames++;
        }
        worst = Math.max(worst, frames);
      }
    }
    return worst;
  });
  expect(worstFrames).toBeLessThanOrEqual(10);

  const root = ancestorByClass(viewport, 'kira-pinned-gutter');
  const gutterState = () =>
    webEval(viewport, (el) => {
      const gutter = el.querySelector<HTMLElement>('[data-testid="grid-gutter-cell"]');
      if (!gutter) throw new Error('no gutter cell');
      const box = gutter.getBoundingClientRect();
      const hit = document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2);
      return {
        sticky: !!el.closest('.kira-gutter-sticky'),
        position: getComputedStyle(gutter).position,
        gutterLeft: box.left,
        viewportLeft: Element.prototype.getBoundingClientRect.call(el).left,
        hit: hit === gutter || gutter.contains(hit),
      };
    });

  await scroll(viewport).to({ top: 0 });
  await settleFrames(page);
  // Read inside the frame after the scroll event: the sticky phase lasts only 150 ms.
  const moving = await webEval(viewport, async (el) => {
    el.scrollLeft = 300;
    await new Promise<void>((r) => el.addEventListener('scroll', () => r(), { once: true }));
    await new Promise<void>((r) => requestAnimationFrame(() => r()));
    return { sticky: !!el.closest('.kira-gutter-sticky') };
  });
  expect(moving.sticky).toBe(true);
  await expect(root).not.toHaveClass(/kira-gutter-sticky/);
  const rest = await gutterState();
  expect(rest.position).toBe('absolute');
  expect(Math.abs(rest.gutterLeft - rest.viewportLeft)).toBeLessThanOrEqual(1);
  expect(rest.hit).toBe(true);

  await webEval(viewport, (el) => {
    el.scrollTop += 2000;
  });
  await settleFrames(page);
  await expect(root).not.toHaveClass(/kira-gutter-sticky/);
  expect(consoleErrors).toEqual([]);
});

test('rows fill the viewport right after each fast vertical scroll, gutter pinned @desktop', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndOpenSpikeGrid(page);
  const viewport = rightViewport(page);
  const rows = page.locator('[data-testid="data-grid"] [data-testid="grid-row"]');
  await expect(gutterCell(page, 0)).toBeVisible();
  const box = await viewport.boundingBox();
  const header = await headerCell(page, 'id').boundingBox();
  if (!box || !header) throw new Error('grid has no bounding box');
  const band = {
    top: header.y + header.height,
    bottom: box.y + (await scroll(viewport).read()).clientHeight,
  };

  // No waiting between a scroll and its read: a frame that lags shows as a gap.
  for (const step of [600, 2000]) {
    for (let i = 1; i <= 8; i++) {
      await scroll(viewport).to({ top: i * step });
      const boxes = [];
      for (let r = 0; r < (await rows.count()); r++) {
        const row = await rows.nth(r).boundingBox();
        if (row) boxes.push(row);
      }
      expect(Math.min(...boxes.map((b) => b.y))).toBeLessThanOrEqual(band.top + 1);
      expect(Math.max(...boxes.map((b) => b.y + b.height))).toBeGreaterThanOrEqual(band.bottom - 1);
    }
  }

  await scroll(viewport).to({ top: 2000, left: 300 });
  const gutter = await page.locator('[data-testid="grid-gutter-cell"]').first().boundingBox();
  expect(Math.abs((gutter?.x ?? Number.NaN) - box.x)).toBeLessThanOrEqual(1);
});
