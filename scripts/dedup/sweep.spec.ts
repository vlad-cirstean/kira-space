import { describe, expect, test } from 'bun:test';
import {
  clusterGroups,
  dedupeRanges,
  type Group,
  overlapShare,
  overlapsRef,
  type Range,
  type Scored,
  selectRanked,
} from './sweep';

const r = (file: string, start: number, end: number): Range => ({ file, start, end });
const group = (...members: Range[]): Group<Range> => ({ sources: ['jscpd'], members });

describe('overlap', () => {
  test('overlapping, touching and nested ranges', () => {
    expect(overlapShare(r('a', 1, 10), r('a', 6, 15))).toBe(0.5);
    expect(overlapShare(r('a', 1, 10), r('a', 10, 20))).toBe(0.1);
    expect(overlapShare(r('a', 1, 10), r('a', 11, 20))).toBe(0);
    expect(overlapShare(r('a', 1, 100), r('a', 20, 30))).toBe(1);
    expect(overlapShare(r('a', 1, 10), r('b', 1, 10))).toBe(0);
  });

  test('dedupe keeps the longer of a pair', () => {
    const kept = dedupeRanges([r('a', 20, 30), r('a', 1, 100), r('a', 200, 210)]);
    expect(kept).toEqual([r('a', 1, 100), r('a', 200, 210)]);
  });
});

describe('clusterGroups', () => {
  test('joins groups sharing an overlapping member', () => {
    const out = clusterGroups([
      group(r('a', 1, 20), r('b', 1, 20)),
      group(r('b', 5, 24), r('c', 1, 20)),
      group(r('x', 1, 20), r('y', 1, 20)),
    ]);
    expect(out.map((g) => g.members.length).sort()).toEqual([2, 3]);
  });

  test('cap blocks a join that would exceed it', () => {
    const many = (file: string, n: number) =>
      group(r('shared', 1, 20), ...Array.from({ length: n }, (_, i) => r(`${file}${i}`, 1, 20)));
    const out = clusterGroups([many('p', 2), many('q', 2), many('s', 2)], 5);
    // first join: shared + 2 + 2 = 5; the third would reach 7 and is skipped
    expect(out.map((g) => g.members.length).sort()).toEqual([3, 5]);
  });
});

describe('ledger overlap', () => {
  const ref = {
    id: 'C-1',
    members: Array.from({ length: 100 }, (_, i) => r(`f${i}`, 1, 10)),
  };
  const mine = (shared: number): Range[] =>
    Array.from({ length: 100 }, (_, i) => r(i < shared ? `f${i}` : `g${i}`, 1, 10));

  test('half drops, just under keeps', () => {
    expect(overlapsRef(mine(50), [ref])).toBe(true);
    expect(overlapsRef(mine(49), [ref])).toBe(false);
  });
});

describe('selectRanked', () => {
  const item = (id: string, score: number, cls: Scored['cls']): Scored => ({
    id,
    score,
    memberLines: 10,
    cls,
  });

  test('floor fills from prod first, rest by rank', () => {
    const items = [
      item('t1', 100, 'test'),
      item('t2', 90, 'test'),
      item('t3', 80, 'test'),
      item('p1', 20, 'prod'),
      item('m1', 10, 'mixed'),
    ];
    // 4 slots, floor 50%: two prod/mixed first, then the best tests
    const out = selectRanked(items, 4, 1000, 0.5).map((s) => s.id);
    expect(out).toEqual(['t1', 't2', 'p1', 'm1']);
  });

  test('line cap skips an item that does not fit', () => {
    const items = [
      item('a', 3, 'prod'),
      { ...item('b', 2, 'prod'), memberLines: 95 },
      item('c', 1, 'prod'),
    ];
    expect(selectRanked(items, 3, 100).map((s) => s.id)).toEqual(['a', 'c']);
  });
});
