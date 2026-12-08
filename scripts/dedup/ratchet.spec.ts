import { describe, expect, test } from 'bun:test';
import { lowerBaseline, parseDupl, parseJscpd, raisedMetrics, unionLines } from './ratchet';

const at = (file: string, start: number, end: number) => ({ file, start, end });

describe('unionLines', () => {
  test('overlapping, nested and touching ranges count each line once', () => {
    expect(unionLines([at('a', 1, 10), at('a', 5, 15)])).toBe(15);
    expect(unionLines([at('a', 1, 20), at('a', 5, 8)])).toBe(20);
    expect(unionLines([at('a', 1, 5), at('a', 6, 10)])).toBe(10);
    expect(unionLines([at('a', 1, 5), at('a', 7, 10)])).toBe(9);
    expect(unionLines([at('a', 3, 3), at('a', 3, 3)])).toBe(1);
  });

  test('files are independent and unordered input is fine', () => {
    expect(unionLines([at('b', 1, 4), at('a', 10, 12), at('b', 3, 6), at('a', 1, 2)])).toBe(6 + 5);
    expect(unionLines([])).toBe(0);
  });
});

describe('tool output on one file', () => {
  test('jscpd and dupl clones of the same file merge to one line set', () => {
    const js = parseJscpd(
      {
        duplicates: [
          {
            firstFile: { name: 'x.ts', start: 1, end: 10 },
            secondFile: { name: 'y.ts', start: 5, end: 14 },
          },
          {
            firstFile: { name: 'x.ts', start: 8, end: 12 },
            secondFile: { name: 'x.ts', start: 30, end: 34 },
          },
        ],
      },
      (n) => `src/${n}`,
    );
    expect(js[0]).toEqual(at('src/x.ts', 1, 10));
    expect(unionLines(js)).toBe(12 + 10 + 5);
    const go = parseDupl(
      'a.go:1-5: duplicate of b.go:10-14\nb.go:10-14: duplicate of a.go:1-5\nnoise line\na.go:4-9: duplicate of b.go:20-25',
    );
    expect(go.length).toBe(6);
    expect(unionLines(go)).toBe(9 + 5 + 6);
  });
});

describe('baseline comparison', () => {
  const baseline = { 'go.prod': 100, 'ts.prod': 50, 'family.cache': 4 };

  test('only a metric above its baseline is raised', () => {
    expect(raisedMetrics(baseline, { 'go.prod': 100, 'ts.prod': 51, 'family.cache': 3 })).toEqual([
      'ts.prod',
    ]);
    expect(raisedMetrics(baseline, { 'go.prod': 99, 'ts.prod': 50, 'family.cache': 4 })).toEqual(
      [],
    );
    expect(raisedMetrics(baseline, { 'family.new': 9 })).toEqual([]);
  });

  test('update lowers values, adopts new metrics and refuses a raise', () => {
    const r = lowerBaseline(baseline, {
      'go.prod': 90,
      'ts.prod': 55,
      'family.cache': 4,
      'family.new': 2,
    });
    expect(r.refused).toEqual(['ts.prod']);
    expect(r.next).toEqual({ 'family.cache': 4, 'family.new': 2, 'go.prod': 90, 'ts.prod': 50 });
    expect(r.changed).toBe(true);
    expect(lowerBaseline(baseline, baseline).changed).toBe(false);
  });
});
