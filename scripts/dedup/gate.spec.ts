import { describe, expect, test } from 'bun:test';
import {
  type Confirmed,
  decide,
  extrapolate,
  flaggedCluster,
  objectFamily,
  splitByPass,
} from './gate';

const P = 450_285;
const shares = { prod: 0.0613, test: 0.0873 };

describe('extrapolate', () => {
  test('E_loc divides by the share, E_sig scales by clone density, E is the lower', () => {
    const N = { prod: 100, test: 100 };
    const r = extrapolate(N, shares, {
      cal: { prod: 50, test: 50 },
      repo: { prod: 200, test: 100 },
    });
    expect(r.E_loc).toBeCloseTo(100 / 0.0613 + 100 / 0.0873, 6);
    expect(r.E_sig).toBeCloseTo(100 * 4 + 100 * 2, 6);
    expect(r.E).toBe(r.E_sig);
  });

  test('a pass without sample clones falls back to its LOC share', () => {
    const r = extrapolate({ prod: 10, test: 0 }, shares, {
      cal: { prod: 0, test: 0 },
      repo: { prod: 999, test: 999 },
    });
    expect(r.E_sig).toBeCloseTo(10 / 0.0613, 6);
  });
});

describe('decide', () => {
  const two = (E: number, C: number, fam = 2) => decide(E, C, fam, P);

  test('threshold boundaries', () => {
    expect(two(0.02 * P, 5)).toBe('go');
    expect(two(0.02 * P - 1, 5)).toBe('limited');
    expect(two(0.005 * P, 5)).toBe('limited');
    expect(two(0.005 * P - 1, 5)).toBe('no-go');
  });

  test('cluster count and family spread', () => {
    expect(two(0.5 * P, 1)).toBe('no-go');
    expect(two(0.5 * P, 2)).toBe('limited');
    expect(two(0.5 * P, 4)).toBe('limited');
    expect(two(0.5 * P, 9, 1)).toBe('limited');
  });
});

describe('flaggedCluster', () => {
  const c = (id: string, netLoc: number): Confirmed => ({
    id,
    type: 'dup',
    netLoc,
    outcome: 'upheld',
    byPass: { prod: netLoc, test: 0 },
  });

  test('flags only a strict majority', () => {
    expect(flaggedCluster([c('a', 50), c('b', 50)])).toBeNull();
    expect(flaggedCluster([c('a', 51), c('b', 49)])?.id).toBe('a');
    expect(flaggedCluster([])).toBeNull();
  });
});

describe('splitByPass', () => {
  test('splits by member lines', () => {
    const out = splitByPass(100, [
      { lines: 30, pass: 'prod' },
      { lines: 10, pass: 'test' },
      { lines: 60, pass: 'prod' },
    ]);
    expect(out).toEqual({ prod: 90, test: 10 });
    expect(splitByPass(5, [])).toEqual({ prod: 0, test: 0 });
  });
});

describe('objectFamily', () => {
  test('reads the family out of a capability id', () => {
    expect(objectFamily('K-sql-identifier-03')).toBe('sql-identifier');
    expect(objectFamily(null)).toBeNull();
    expect(objectFamily('other')).toBeNull();
  });
});
