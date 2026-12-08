import type { CDPSession, Page } from '@playwright/test';
import { expect, studioTest as test } from '../fixtures';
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
async function openLayerProbe(page: Page): Promise<{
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
  expect(await probe.canvasLayers()).toBe(0);

  await viewport.evaluate((el) => {
    el.scrollLeft = 300;
  });
  // The sideways scroll runs per-row sticky for 150 ms; the vertical fling follows at rest.
  await expect.poll(() => viewport.evaluate((el) => !el.closest('.kira-gutter-sticky'))).toBe(true);
  await viewport.evaluate((el) => {
    el.scrollTop += 3000;
  });
  expect(await probe.canvasLayers()).toBe(0);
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
