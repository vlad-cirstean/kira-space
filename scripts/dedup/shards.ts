#!/usr/bin/env bun
/**
 * Adjudication shards from testdata/candidates.json. Usage: bun scripts/dedup/shards.ts
 * Writes testdata/shards.json once; refuses once any verdict file exists.
 */
import { existsSync, readdirSync } from 'node:fs';
import { dataPath, ROOT, readJson, STREAMS, writeJson } from './config';
import type { Candidate, Shard } from './schema';

const MAX_CANDIDATES = 8;
const MAX_LINES = 1500;
const MAX_LIGHT = 20;

const memberLines = (c: Candidate) => c.members.reduce((a, m) => a + m.lines, 0);

/** Next-fit packing in order; an oversized candidate closes the shard and stands alone. */
function pack(items: readonly Candidate[], maxCount: number, maxLines: number): Candidate[][] {
  const shards: Candidate[][] = [];
  let cur: Candidate[] = [];
  let lines = 0;
  for (const c of items) {
    const n = memberLines(c);
    if (n > maxLines) {
      if (cur.length > 0) shards.push(cur);
      shards.push([c]);
      cur = [];
      lines = 0;
      continue;
    }
    if (cur.length >= maxCount || lines + n > maxLines) {
      shards.push(cur);
      cur = [];
      lines = 0;
    }
    cur.push(c);
    lines += n;
  }
  if (cur.length > 0) shards.push(cur);
  return shards;
}

/** Non-exempt candidates by `estLines` desc; dead and library ones pack apart, 20 per shard. */
export function buildShards(candidates: readonly Candidate[]): Shard[] {
  const live = candidates
    .filter((c) => c.exempt === null)
    .sort((a, b) => b.estLines - a.estLines || (a.id < b.id ? -1 : 1));
  const light = (c: Candidate) => c.type === 'dead' || c.type === 'library';
  const groups = [
    ...pack(
      live.filter((c) => !light(c)),
      MAX_CANDIDATES,
      MAX_LINES,
    ),
    ...pack(live.filter(light), MAX_LIGHT, Number.POSITIVE_INFINITY),
  ];
  return groups.map((g, i) => ({
    id: `H${String(i + 1).padStart(3, '0')}`,
    stream: STREAMS[i % STREAMS.length],
    candidates: g.map((c) => c.id),
    lines: g.reduce((a, c) => a + memberLines(c), 0),
  }));
}

function main(): number {
  const verdicts = dataPath(ROOT, 'verdicts');
  if (existsSync(verdicts) && readdirSync(verdicts).some((n) => n.endsWith('.json'))) {
    console.error('shards: refuse to rewrite, verdict files exist');
    return 1;
  }
  const candidates = readJson<Candidate[] | { candidates: Candidate[] }>(
    dataPath(ROOT, 'candidates.json'),
  );
  const list = Array.isArray(candidates) ? candidates : candidates.candidates;
  const shards = buildShards(list);
  const packed = new Set(shards.flatMap((s) => s.candidates));
  const missing = list.filter((c) => c.exempt === null && !packed.has(c.id));
  if (missing.length > 0) {
    console.error(`shards: ${missing.length} non-exempt candidates without a shard`);
    return 1;
  }
  writeJson(dataPath(ROOT, 'shards.json'), { shards });
  console.log(`shards: ${shards.length} shards for ${packed.size} candidates`);
  return 0;
}

if (import.meta.main) process.exit(main());
