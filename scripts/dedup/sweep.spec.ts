import { describe, expect, test } from 'bun:test';
import {
  clusterId,
  edgeDrop,
  type Facts,
  matchCandidate,
  partition,
  type SplitEdge,
  splitMembers,
} from './sweep';

const facts = (o: Partial<Facts> = {}): Facts => ({
  cls: 'prod',
  entry: false,
  lines: 10,
  thin: false,
  ...o,
});

describe('edgeDrop', () => {
  test('classes: a test helper joins a prod row at 0.90, a test entry never does', () => {
    const helper = facts({ cls: 'test' });
    expect(edgeDrop(helper, facts(), 0.91, false)).toBeNull();
    expect(edgeDrop(helper, facts(), 0.89, false)).toBe('class');
    expect(edgeDrop(facts({ cls: 'test', entry: true }), facts(), 0.99, false)).toBe('class');
    expect(edgeDrop(facts({ cls: 'test' }), facts({ cls: 'test' }), 0.8, false)).toBeNull();
  });

  test('a row calling the other, or a thin wrapper, drops the edge', () => {
    expect(edgeDrop(facts(), facts(), 0.99, true)).toBe('caller');
    expect(edgeDrop(facts({ thin: true }), facts(), 0.99, false)).toBe('thin');
  });
});

const edge = (a: number, b: number, cos: number, hold = false): SplitEdge => ({
  a,
  b,
  cos,
  hold,
});

describe('splitMembers', () => {
  const lines = (m: number) => 100 - m;

  test('a component over the cap splits at the first level that separates it', () => {
    // Two blocks of 6 joined by one 0.86 edge: level 0.85 holds it, 0.88 cuts it.
    const block = (from: number) =>
      Array.from({ length: 6 }, (_, k) => edge(from, from + k, 0.97)).filter((e) => e.a !== e.b);
    const edges = [...block(0), ...block(6), edge(0, 6, 0.86)];
    const members = Array.from({ length: 12 }, (_, k) => k);
    const parts = splitMembers(members, edges, lines, 10);
    expect(parts.map((p) => p.length).sort()).toEqual([6, 6]);
  });

  test('an S edge holds across levels: the bridge stays, so no level splits the pair of blocks', () => {
    const block = (from: number) =>
      Array.from({ length: 5 }, (_, k) => edge(from, from + k + 1, 0.97));
    const members = Array.from({ length: 12 }, (_, k) => k);
    const weak = [...block(0), ...block(6), edge(0, 6, 0.5)];
    expect(splitMembers(members, weak, lines, 10)).toHaveLength(2);
    const bridged = [...block(0), ...block(6), edge(0, 6, 0.5, true)];
    const parts = splitMembers(members, bridged, lines, 10);
    expect(parts).toHaveLength(1);
    expect(parts[0]).toHaveLength(10);
  });

  test('past the last level the longest members stay', () => {
    const members = Array.from({ length: 12 }, (_, k) => k);
    const edges = members.slice(1).map((m) => edge(0, m, 0.99));
    // Star around 0 never separates; singletons would drop only if a level cut them.
    const parts = splitMembers(members, edges, lines, 10);
    expect(parts).toHaveLength(1);
    expect(parts[0]).toHaveLength(10);
    expect(parts[0]).toContain(0);
  });
});

describe('partition', () => {
  const lines = () => 10;

  test('a group of only shared members drops, one shared member keeps its group', () => {
    const edges = [edge(0, 1, 0.95), edge(2, 3, 0.95)];
    const shared = (m: number) => m === 0 || m === 1 || m === 2;
    const out = partition(edges, lines, shared);
    expect(out.sharedDropped).toBe(1);
    expect(out.groups).toEqual([[2, 3]]);
  });
});

describe('clusterId', () => {
  test('stable under member order, prefix by kind', () => {
    expect(clusterId('S', ['b#y~1', 'a#x~1'])).toBe(clusterId('S', ['a#x~1', 'b#y~1']));
    expect(clusterId('S', ['a#x~1'])).toMatch(/^S-[0-9a-f]{8}$/);
    expect(clusterId('F', ['a#x~1']).slice(2)).toBe(clusterId('S', ['a#x~1']).slice(2));
  });
});

describe('matchCandidate', () => {
  const cands = [
    { id: 'C-low', keys: ['a', 'b', 'c'], priority: 5 },
    { id: 'C-high', keys: ['b', 'c', 'd'], priority: 9 },
    { id: 'C-one', keys: ['a', 'z'], priority: 50 },
  ];

  test('needs two shared keys; two candidates tie to the higher priority', () => {
    expect(matchCandidate(['b', 'c'], cands)).toBe('C-high');
    expect(matchCandidate(['a', 'z', 'q'], cands)).toBe('C-one');
    expect(matchCandidate(['a', 'q'], cands)).toBeNull();
  });
});
