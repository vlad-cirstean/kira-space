// Hit parity: one scenario runs step by step on the real window and on the in-process host. Every
// event goes to the same coordinates (taken from the window) on both, so a different layout or hit
// test shows as a different selected cell, not only as a moved box.

import { afterAll, beforeAll, expect, test } from 'bun:test';
import { type App, launch, type NodeInfo } from './driver';
import { launchTestHost, type TestHostApp } from './testhost';

const BIG_ROWS = `${import.meta.dir}/../examples/grid/testdata/big-rows.json`;
const BOX_TOLERANCE = 1;

let windowApp: App;
let inprocess: TestHostApp;
let steps = 0;

const ARGS = ['--fixture', BIG_ROWS];

/** What a scenario step drives, on either side. */
type Driven = Pick<App, 'mouse' | 'wheel' | 'press' | 'type' | 'clipboard' | 'frame' | 'nodes'>;

const both = async <T>(f: (app: Driven) => Promise<T>): Promise<[T, T]> => [
  await f(windowApp),
  await f(inprocess),
];

const ids = (nodes: NodeInfo[]) => nodes.map((n) => n.id);
// A cell's `/text` child repeats its flag; the cell itself names the selection.
const selected = (nodes: NodeInfo[]) =>
  ids(nodes.filter((n) => n.selected && !n.id.endsWith('/text')));

// The window hook also lists each text and the viewport on their own; the host's tree holds them
// inside their cells.
const cellsOf = (nodes: NodeInfo[]) =>
  nodes
    .filter((n) => !/\/(text|badge)$/.test(n.id) && n.id !== 'grid-viewport')
    .sort((a, b) => a.id.localeCompare(b.id));

// Compares everything a spec can read, and returns the window's picture of the state.
const same = async (step: string): Promise<NodeInfo[]> => {
  steps += 1;
  const [a, b] = (await both((app) => app.nodes(''))).map(cellsOf);
  expect({ step, ids: ids(b) }).toEqual({ step, ids: ids(a) });
  const moved = a.flatMap((n, i) => {
    const m = b[i];
    const off = (['x', 'y', 'w', 'h'] as const).some((k) => Math.abs(n[k] - m[k]) > BOX_TOLERANCE);
    return off ? [`${n.id}: ${n.x},${n.y},${n.w},${n.h} != ${m.x},${m.y},${m.w},${m.h}`] : [];
  });
  expect({ step, moved }).toEqual({ step, moved: [] });
  expect({ step, selected: selected(b) }).toEqual({ step, selected: selected(a) });
  expect({ step, text: b.map((n) => n.text) }).toEqual({ step, text: a.map((n) => n.text) });
  const [clipA, clipB] = await both((app) => app.clipboard());
  expect({ step, clipboard: clipB }).toEqual({ step, clipboard: clipA });
  return a;
};

const node = async (id: string): Promise<NodeInfo> => {
  const found = await windowApp.find(id);
  if (!found) throw new Error(`no ${id}`);
  return found;
};

type Point = [number, number];
const centre = (n: NodeInfo): Point => [n.x + n.w / 2, n.y + n.h / 2];

const click = async ([x, y]: Point, clicks = 1) => {
  await both(async (app) => {
    await app.mouse('move', x, y);
    for (let count = 1; count <= clicks; count++) {
      await app.mouse('down', x, y, [], count);
      await app.mouse('up', x, y, [], count);
    }
    await app.frame();
  });
};

beforeAll(async () => {
  windowApp = await launch('grid', ARGS, { KIRA_POC_WINDOW: '746x440' });
  inprocess = await launchTestHost('grid', ARGS, 746, 440);
  await windowApp.node('grid-cell:0:id').waitVisible();
  await windowApp.setClipboard('');
  await inprocess.setClipboard('');
}, 600_000);

afterAll(async () => {
  await windowApp?.close();
  await inprocess?.close();
  console.log(`parity: ${steps} states compared`);
});

test('same boxes and same cell hit', async () => {
  await same('initial');

  for (const id of ['grid-cell:0:id', 'grid-cell:3:hash', 'grid-cell:7:id']) {
    const n = await node(id);
    const [cx, cy] = centre(n);
    const points: [string, Point][] = [
      ['centre', [cx, cy]],
      ['left edge', [n.x + 1, cy]],
      ['right edge', [n.x + n.w - 1, cy]],
      ['top edge', [cx, n.y + 1]],
      ['bottom edge', [cx, n.y + n.h - 1]],
    ];
    for (const [where, at] of points) {
      await click(at);
      const after = await same(`click ${id} ${where}`);
      expect({ where, selected: selected(after) }).toEqual({ where, selected: [id] });
    }
  }

  await click(centre(await node('grid-gutter:2')));
  expect(selected(await same('click gutter')).length).toBeGreaterThan(1);

  await click(centre(await node('grid-header:id')));
  expect(selected(await same('click header')).length).toBeGreaterThan(1);

  const [fromX, fromY] = centre(await node('grid-cell:1:id'));
  const [toX, toY] = centre(await node('grid-cell:4:hash'));
  await both(async (app) => {
    await app.mouse('move', fromX, fromY);
    await app.mouse('down', fromX, fromY);
    await app.mouse('move', (fromX + toX) / 2, (fromY + toY) / 2);
    await app.mouse('move', toX, toY);
    await app.mouse('up', toX, toY);
    await app.frame();
  });
  expect(selected(await same('drag select')).length).toBeGreaterThan(1);
  await both((app) => app.press('secondary-c'));
  await same('copy drag selection');

  const [wheelX, wheelY] = centre(await node('grid-cell:4:id'));
  for (const [dx, dy] of [
    [0, 200],
    [0, -80],
    [240, 0],
    [-240, 0],
    [0, -1000],
  ]) {
    await both(async (app) => {
      await app.wheel(wheelX, wheelY, dx, dy);
      await app.frame();
    });
    const after = await same(`wheel ${dx},${dy}`);
    // The first step must move the rows, or the wheel steps prove nothing.
    if (dy === 200) expect(ids(after)).not.toContain('grid-cell:0:id');
  }

  await click(centre(await node('grid-cell:2:hash')), 2);
  await same('open editor');
  await both((app) => app.type('parity'));
  await same('type in editor');
  await both((app) => app.press('enter'));
  const committed = await same('commit edit');
  expect(committed.find((n) => n.id === 'grid-cell:2:hash')?.text).toBe('parity');
  await click(centre(await node('grid-cell:2:hash')));
  await both((app) => app.press('secondary-c'));
  await same('copy edited cell');
  expect(await inprocess.clipboard()).toBe('parity');
}, 600_000);
