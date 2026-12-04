import { describe, expect, test } from 'bun:test';
import type { Candidate, CandidateType } from './schema';
import { buildShards } from './shards';

function candidate(id: string, type: CandidateType, lines: number[], exempt: string | null = null) {
  return {
    id,
    type,
    capability: null,
    sources: [],
    exempt,
    estLines: lines.reduce((a, b) => a + b, 0),
    members: lines.map((n, i) => ({
      id: `${id}-${i}`,
      file: `f${i}.go`,
      line: 1,
      end: n,
      lines: n,
      generic: true,
      label: '',
    })),
  } satisfies Candidate;
}

describe('buildShards', () => {
  const list: Candidate[] = [
    ...Array.from({ length: 19 }, (_, i) => candidate(`C-dup${i}`, 'dup', [100, 100])),
    candidate('C-huge', 'dup', [2000, 10]),
    candidate('C-exempt', 'dup', [50, 50], 'E2'),
    ...Array.from({ length: 25 }, (_, i) => candidate(`C-dead${i}`, 'dead', [30])),
    candidate('C-lib', 'library', [40]),
  ];
  const shards = buildShards(list);
  const byId = new Map(list.map((c) => [c.id, c]));
  const lines = (ids: string[]) =>
    ids.reduce((a, id) => a + (byId.get(id)?.members.reduce((x, m) => x + m.lines, 0) ?? 0), 0);

  test('every non-exempt candidate lands in exactly one shard, exempt in none', () => {
    const packed = shards.flatMap((s) => s.candidates).sort();
    const expected = list
      .filter((c) => c.exempt === null)
      .map((c) => c.id)
      .sort();
    expect(packed).toEqual(expected);
  });

  test('heavy shards hold at most 8 candidates and 1,500 lines, an oversized one stands alone', () => {
    const heavy = shards.filter((s) => s.candidates.some((id) => byId.get(id)?.type === 'dup'));
    for (const s of heavy) {
      expect(s.candidates.length).toBeLessThanOrEqual(8);
      if (s.candidates.length > 1) expect(lines(s.candidates)).toBeLessThanOrEqual(1500);
    }
    expect(shards.find((s) => s.candidates.includes('C-huge'))?.candidates).toEqual(['C-huge']);
  });

  test('dead and library candidates pack apart, 20 per shard', () => {
    const light = shards.filter((s) => s.candidates.every((id) => byId.get(id)?.type !== 'dup'));
    expect(light.map((s) => s.candidates.length)).toEqual([20, 6]);
  });

  test('ids run H001 up and streams rotate A to D', () => {
    expect(shards.map((s) => s.id)).toEqual(
      shards.map((_, i) => `H${String(i + 1).padStart(3, '0')}`),
    );
    expect(shards.slice(0, 5).map((s) => s.stream)).toEqual(['A', 'B', 'C', 'D', 'A']);
  });
});
