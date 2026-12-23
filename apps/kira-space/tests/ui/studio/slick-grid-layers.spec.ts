import type { CDPSession } from '@playwright/test';
import type { UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import { scroll } from '@workbench/testing/ui/driver/web';
import { studioTest as test } from '../fixtures';
import { gridScroller } from './support/grid';
import { CONTROL, connectAndOpenSpikeGrid, PORT } from './support/spikeGrid';

interface Layer {
  backendNodeId?: number;
}
interface LayerTreeEvent {
  layers?: Layer[];
}
interface ResolvedNode {
  object: { objectId?: string };
}
interface CallResult {
  result: { value?: boolean };
}

/** Layer-tree probe: the session stays open so every later commit reports its layer tree. */
async function openLayerProbe(page: UiPage): Promise<{
  canvasLayers: () => Promise<number>;
  close: () => Promise<void>;
}> {
  const cdp: CDPSession = await page.context().newCDPSession(page);
  let layers: Layer[] = [];
  cdp.on('LayerTree.layerTreeDidChange', (e: LayerTreeEvent) => {
    layers = e.layers ?? [];
  });
  await cdp.send('DOM.enable');
  await cdp.send('LayerTree.enable');
  return {
    // Counts layers backed by an element inside `.grid-canvas`, after two frames for the commit.
    async canvasLayers() {
      await page.evaluate(
        () =>
          new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r()))),
      );
      await expect.poll(() => layers.length).toBeGreaterThan(0);
      let hits = 0;
      for (const layer of layers) {
        if (layer.backendNodeId === undefined) continue;
        const node = (await cdp
          .send('DOM.resolveNode', { backendNodeId: layer.backendNodeId })
          .catch(() => null)) as ResolvedNode | null;
        const objectId = node?.object.objectId;
        if (!objectId) continue;
        const res = (await cdp.send('Runtime.callFunctionOn', {
          objectId,
          functionDeclaration: "function () { return !!this.closest?.('.grid-canvas'); }",
          returnByValue: true,
        })) as CallResult;
        if (res.result.value) hits++;
      }
      return hits;
    },
    close: () => cdp.detach(),
  };
}

test('P848 — fast scroll mounts grid rows without compositor layers', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndOpenSpikeGrid(page);
  const viewport = gridScroller(page);
  const probe = await openLayerProbe(page);

  await viewport.evaluate((el) => {
    el.scrollTop = Math.floor((el.scrollHeight - el.clientHeight) / 2);
  });
  await expect.poll(() => probe.canvasLayers(), { timeout: 10_000 }).toBe(0);

  await scroll(viewport).to({ left: 300 });
  // The sideways scroll runs per-row sticky for 150 ms; the vertical fling follows at rest.
  await expect.poll(() => viewport.evaluate((el) => !el.closest('.kira-gutter-sticky'))).toBe(true);
  await viewport.evaluate((el) => {
    el.scrollTop += 3000;
  });
  await expect.poll(() => probe.canvasLayers(), { timeout: 10_000 }).toBe(0);
  const offset = await viewport.evaluate((el) => {
    const gutter = el.querySelector('[data-testid="grid-gutter-cell"]');
    return (
      (gutter?.getBoundingClientRect().left ?? Number.NaN) -
      Element.prototype.getBoundingClientRect.call(el).left
    );
  });
  expect(Math.abs(offset)).toBeLessThanOrEqual(1);
  await probe.close();
});

interface TraceEvent {
  name?: string;
  args?: { elementCount?: number };
}
interface TraceChunk {
  value: TraceEvent[];
}

/** Sums `UpdateLayoutTree.elementCount` (restyled elements) over the frames `drive` runs. */
async function restyledElements(page: UiPage, drive: () => Promise<void>): Promise<number> {
  const cdp = await page.context().newCDPSession(page);
  const events: TraceEvent[] = [];
  cdp.on('Tracing.dataCollected', (chunk: TraceChunk) => {
    events.push(...chunk.value);
  });
  const done = new Promise<void>((resolve) => cdp.once('Tracing.tracingComplete', () => resolve()));
  await cdp.send('Tracing.start', {
    categories: 'devtools.timeline',
    transferMode: 'ReportEvents',
  });
  await drive();
  await page.evaluate(
    () => new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r()))),
  );
  await cdp.send('Tracing.end');
  await done;
  await cdp.detach();
  return events
    .filter((e) => e.name === 'UpdateLayoutTree')
    .reduce((sum, e) => sum + (e.args?.elementCount ?? 0), 0);
}

test('P859 — sideways and diagonal scroll restyle the gutter, not the grid', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndOpenSpikeGrid(page);
  const viewport = gridScroller(page);
  const mountedCells = await viewport.evaluate(
    (el) => el.querySelectorAll('.grid-canvas .slick-cell').length,
  );
  const steps = 20;
  const run = (dy: number, dx: number): Promise<void> =>
    viewport.evaluate(
      (el, { y, x, n }) =>
        new Promise<void>((resolve) => {
          let i = 0;
          const tick = (): void => {
            el.scrollTop += y;
            el.scrollLeft += x;
            if (++i < n) requestAnimationFrame(tick);
            else resolve();
          };
          requestAnimationFrame(tick);
        }),
      { y: dy, x: dx, n: steps },
    );
  const sideways = await restyledElements(page, () => run(0, 40));
  await scroll(viewport).to({ left: 0 });
  await page.evaluate(() => new Promise((r) => setTimeout(r, 400)));
  const diagonal = await restyledElements(page, () => run(4, 3));
  // A whole-grid restyle per step (inherited custom property) is ~mountedCells * 2 per step.
  expect(sideways / steps).toBeLessThan(mountedCells / 4);
  expect(diagonal / steps).toBeLessThan(mountedCells / 4);
});
