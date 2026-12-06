import { describe, expect, test } from 'bun:test';
import type { Row } from './capindex';
import { buildFlows, carryFlows, type Flow, type FlowGraph } from './flows';

const row = (file: string, symbol: string, line = 1): Row => ({
  file,
  symbol,
  line,
  label: '-',
  src: 's',
  hash: `${symbol}`.padEnd(12, '0').slice(0, 12),
  desc: `stub of ${symbol}`,
});

/** Graph from `caller: [callee, ...]` (key order is call line) and body sizes (default 5). */
const graph = (calls: Record<string, string[]>, size: Record<string, number> = {}): FlowGraph => {
  const keys = new Set(Object.entries(calls).flatMap(([k, v]) => [k, ...v]));
  return {
    calls: new Map(
      Object.entries(calls).map(([k, v]) => [k, new Map(v.map((c, i) => [c, i + 1]))]),
    ),
    size: new Map([...keys].map((k) => [k, size[k] ?? 5])),
  };
};
const k = (file: string, name: string) => `${file}#${name}~1`;

describe('buildFlows', () => {
  test('members stay in the entry directory and class, shared helpers out, one big member is no flow', () => {
    const rows = [
      row('a/x.ts', 'entry'),
      row('a/x.ts', 'h1'),
      row('a/y.ts', 'h2'),
      row('a/x.ts', 'shared'),
      row('b/z.ts', 'cross'),
      row('a/x.test.ts', 'fixture'),
      row('a/x.ts', 'tiny'),
      row('a/x.ts', 'u1'),
      row('a/x.ts', 'u2'),
      row('a/x.ts', 'u3'),
      row('a/x.ts', 'lonely'),
    ];
    const g = graph(
      {
        [k('a/x.ts', 'entry')]: [
          k('a/x.ts', 'h1'),
          k('a/y.ts', 'h2'),
          k('a/x.ts', 'shared'),
          k('b/z.ts', 'cross'),
          k('a/x.test.ts', 'fixture'),
          k('a/x.ts', 'tiny'),
        ],
        [k('a/x.ts', 'u1')]: [k('a/x.ts', 'shared')],
        [k('a/x.ts', 'u2')]: [k('a/x.ts', 'shared')],
        [k('a/x.ts', 'u3')]: [k('a/x.ts', 'shared')],
        [k('a/x.ts', 'lonely')]: [k('a/x.ts', 'h1')],
      },
      { [k('a/x.ts', 'tiny')]: 1 },
    );
    const flows = buildFlows(rows, g);
    expect(flows.map((f) => f.entry)).toEqual([k('a/x.ts', 'entry')]);
    expect(flows[0].members).toEqual([k('a/x.ts', 'h1'), k('a/y.ts', 'h2'), k('a/x.ts', 'tiny')]);
  });

  test('a flow only its single caller flow wraps is dropped', () => {
    const rows = ['wrap', 'entry', 'h1', 'h2'].map((n) => row('a/x.ts', n));
    const g = graph({
      [k('a/x.ts', 'wrap')]: [k('a/x.ts', 'entry')],
      [k('a/x.ts', 'entry')]: [k('a/x.ts', 'h1'), k('a/x.ts', 'h2')],
    });
    expect(buildFlows(rows, g).map((f) => f.entry)).toEqual([k('a/x.ts', 'wrap')]);
  });
});

describe('carryFlows', () => {
  const flow = (entry: string, src: Flow['src'], hash: string): Flow => ({
    entry,
    members: [],
    line: 1,
    label: src === 'c' ? '-' : 'read.file',
    desc: src === 'c' ? '-' : 'reads a file',
    src,
    hash,
  });

  test('label follows the entry through the key map, a changed hash lowers it, gone entries drop', () => {
    const old = [
      flow('a#same~1', 'G', 'aaa'),
      flow('a#moved~1', 'F', 'bbb'),
      flow('a#gone~1', 'G', 'ccc'),
    ];
    const built = [
      flow('b#same~1', 'c', 'aaa'),
      flow('b#moved~1', 'c', 'zzz'),
      flow('b#fresh~1', 'c', 'ddd'),
    ];
    const keyMap = new Map([
      ['a#same~1', 'b#same~1'],
      ['a#moved~1', 'b#moved~1'],
    ]);
    const { flows, report } = carryFlows(old, built, keyMap);
    expect(flows.map((f) => [f.entry, f.src, f.label])).toEqual([
      ['b#same~1', 'G', 'read.file'],
      ['b#moved~1', 'f', 'read.file'],
      ['b#fresh~1', 'c', '-'],
    ]);
    expect(report).toEqual({ kept: 2, added: 1, lowered: 1, dropped: 1 });
  });
});
