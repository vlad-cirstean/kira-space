#!/usr/bin/env bun
/**
 * Adjudication shards from testdata/candidates.json. Usage: bun scripts/dedup/shards.ts
 * Writes testdata/shards.json once; refuses once any verdict file exists.
 * `--append` adds shards for candidates without one and leaves existing shards untouched.
 */
import { existsSync, readdirSync } from 'node:fs';
import { parseArgs } from 'node:util';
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

/**
 * Shards for candidates no shard holds, ids continuing after the last one, streams continuing the
 * round-robin. `order` ranks candidates by id (selection rank); the rest follow by `estLines`.
 * Dead candidates pack light, as in `buildShards`; library ones pack like dup.
 */
export function appendShards(
  existing: readonly Shard[],
  candidates: readonly Candidate[],
  order: readonly string[] = [],
): Shard[] {
  const taken = new Set(existing.flatMap((s) => s.candidates));
  const rank = new Map(order.map((id, i) => [id, i]));
  const open = candidates
    .filter((c) => c.exempt === null && !taken.has(c.id))
    .sort(
      (a, b) =>
        (rank.get(a.id) ?? Number.POSITIVE_INFINITY) -
          (rank.get(b.id) ?? Number.POSITIVE_INFINITY) ||
        b.estLines - a.estLines ||
        (a.id < b.id ? -1 : 1),
    );
  const groups = [
    ...pack(
      open.filter((c) => c.type !== 'dead'),
      MAX_CANDIDATES,
      MAX_LINES,
    ),
    ...pack(
      open.filter((c) => c.type === 'dead'),
      MAX_LIGHT,
      Number.POSITIVE_INFINITY,
    ),
  ];
  const first = existing.reduce((a, s) => Math.max(a, Number(s.id.slice(1))), 0);
  return groups.map((g, i) => ({
    id: `H${String(first + i + 1).padStart(3, '0')}`,
    stream: STREAMS[(existing.length + i) % STREAMS.length],
    candidates: g.map((c) => c.id),
    lines: g.reduce((a, c) => a + memberLines(c), 0),
  }));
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

/** Selection order of `testdata/sweep/selection.json`, track by track; empty without the file. */
function selectionOrder(): string[] {
  const path = dataPath(ROOT, 'sweep', 'selection.json');
  if (!existsSync(path)) return [];
  const sel = readJson<{ tracks: Record<string, { selected: { id: string }[] }> }>(path);
  return ['dup', 'ui', 'library', 'dead'].flatMap((t) =>
    (sel.tracks[t]?.selected ?? []).map((s) => s.id),
  );
}

function append(list: readonly Candidate[]): number {
  const path = dataPath(ROOT, 'shards.json');
  const existing = readJson<{ shards: Shard[] }>(path).shards;
  const ids = new Set(list.map((c) => c.id));
  const gone = existing.flatMap((s) => s.candidates).filter((id) => !ids.has(id));
  if (gone.length > 0) {
    console.error(`shards: --append would change existing shards, ${gone[0]} left candidates.json`);
    return 1;
  }
  const added = appendShards(existing, list, selectionOrder());
  writeJson(path, { shards: [...existing, ...added] });
  console.log(`shards: appended ${added.length} shards, ${existing.length + added.length} in all`);
  return 0;
}

function main(): number {
  const { values: o } = parseArgs({ options: { append: { type: 'boolean', default: false } } });
  const verdicts = dataPath(ROOT, 'verdicts');
  if (!o.append && existsSync(verdicts) && readdirSync(verdicts).some((n) => n.endsWith('.json'))) {
    console.error('shards: refuse to rewrite, verdict files exist');
    return 1;
  }
  const candidates = readJson<Candidate[] | { candidates: Candidate[] }>(
    dataPath(ROOT, 'candidates.json'),
  );
  const list = Array.isArray(candidates) ? candidates : candidates.candidates;
  if (o.append) return append(list);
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
