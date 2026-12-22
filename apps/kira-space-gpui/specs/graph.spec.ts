// The GPUI git graph against the dump of the web graph's own layout: every visible row's lane,
// colour, node kind, head and edge count, at the top and after wheel jumps. A row missing at a
// viewport border, or an edge missing from a row, fails.

import { afterAll, beforeAll, describe, expect, test } from 'bun:test';
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { type App, launch, type NodeInfo } from './driver';

const DUMP = '/tmp/gpui-graph';
const SCRIPT = `${import.meta.dir}/../examples/graph/scripts/dump.ts`;

interface Row {
  lane: number;
  color: number;
  kind: string;
  head: boolean;
  segments: number;
}

beforeAll(() => {
  execFileSync('bun', [SCRIPT, DUMP], { stdio: 'inherit' });
}, 60_000);

const index = (node: NodeInfo) => Number(node.id.slice('graph-row:'.length));

// Returns the index of the first visible row after checking them all.
const check = async (app: App, rows: Row[]): Promise<number> => {
  const list = await app.node('graph-list').waitVisible();
  const visible = (await app.nodes('graph-row:'))
    .filter((n) => n.y < list.y + list.h && n.y + n.h > list.y)
    .sort((a, b) => index(a) - index(b));
  const first = visible[0] as NodeInfo;
  const last = visible.at(-1) as NodeInfo;
  expect(first.y).toBeLessThanOrEqual(list.y);
  expect(last.y + last.h).toBeGreaterThanOrEqual(list.y + list.h);
  expect(visible.map(index)).toEqual(visible.map((_, i) => index(first) + i));
  for (const node of visible) {
    const row = rows[index(node)] as Row;
    expect<Record<string, unknown>>({ row: index(node), ...node.attrs }).toEqual({
      row: index(node),
      lane: String(row.lane),
      color: String(row.color),
      kind: row.kind,
      head: String(row.head),
      segments: String(row.segments),
    });
  }
  return index(first);
};

for (const dataset of ['repo', 'busy']) {
  describe(dataset, () => {
    let app: App;
    let rows: Row[];

    beforeAll(async () => {
      rows = JSON.parse(readFileSync(`${DUMP}/${dataset}.json`, 'utf8')) as Row[];
      app = await launch('graph', [`${DUMP}/${dataset}.bin`], { KIRA_POC_WINDOW: '1024x640' });
    }, 600_000);

    afterAll(async () => {
      await app.close();
    });

    test('visible rows equal the dump, at the top and after jumps', async () => {
      expect(await check(app, rows)).toBe(0);
      let previous = 0;
      // A part of a row, a screen, far jumps in both directions, then past the end.
      for (const dy of [13, 640, 100_000, 456, 500_000, -250_000, 27, 10_000_000]) {
        await app.wheel(500, 300, 0, dy);
        const first = await check(app, rows);
        if (Math.abs(dy) >= 640) expect(first).not.toBe(previous);
        previous = first;
      }
      const list = await app.node('graph-list').waitVisible();
      const bottom = await app.node(`graph-row:${rows.length - 1}`).waitVisible();
      expect(bottom.y + bottom.h).toBeCloseTo(list.y + list.h, 0);
    }, 120_000);
  });
}
