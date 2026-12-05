#!/usr/bin/env bun
/**
 * Query set of the retrieval experiment (d): targets, author prompts' data, mechanical rejects.
 *   bun scripts/dedup/dquery.ts --plan          writes d/targets.json and the author units
 *   bun scripts/dedup/dquery.ts --plan-extra    adds the 8 reserve targets as unit d:Q5
 *   bun scripts/dedup/dquery.ts --ingest        merges d/authored/*.json into d/queries.json
 * Authors see opaque handles (`Q1-03`) and the seed member's file:line only.
 */
import { existsSync, readFileSync } from 'node:fs';
import { basename } from 'node:path';
import { parseArgs } from 'node:util';
import { loadCandidates } from './candidates';
import { dataPath, ROOT, readJson, seededRandom, shuffled, writeJson } from './config';
import { isGateCluster } from './gate';
import type { LedgerEntry } from './ledger';
import { sliceClass } from './manifest';
import { BASE_SHA, p808, rel, upsertUnits } from './p808common';
import { loadRecords } from './reduce';
import type { Query } from './retrieval';
import { loadTree } from './validate';

export const BATCH = 10;
const CLUSTERS = 24;
const GENERIC = 16;
const EXTRA = 8;
export const FLOOR = 40;

export interface Seed {
  id: string;
  file: string;
  line: number;
  end: number;
  name: string;
}

export interface Target {
  handle: string;
  id: string;
  kind: 'cluster' | 'generic';
  seed: Seed;
  members: { id: string; file: string; name: string }[];
}

const parseId = (id: string) => {
  const hash = id.indexOf('#');
  return { file: id.slice(0, hash), name: id.slice(hash + 1, id.lastIndexOf('@')) };
};

export function derive(): { targets: Target[]; reserve: Target[] } {
  const ledger = readJson<{ entries: LedgerEntry[] }>(dataPath(ROOT, 'ledger.json')).entries;
  const byId = new Map(loadCandidates().map((c) => [c.id, c]));
  const inLedger = new Set(
    ledger.flatMap((e) => byId.get(e.candidate)?.members.map((m) => m.id) ?? []),
  );
  const clusters = ledger
    .filter(isGateCluster)
    .sort((a, b) => b.netLoc - a.netLoc || (a.candidate < b.candidate ? -1 : 1))
    .slice(0, CLUSTERS)
    .map((e) => {
      const c = byId.get(e.candidate);
      if (!c) throw new Error(`candidate ${e.candidate} missing`);
      const seed = [...c.members].sort((a, b) => b.lines - a.lines || (a.id < b.id ? -1 : 1))[0];
      return {
        id: c.id,
        kind: 'cluster' as const,
        seed: {
          id: seed.id,
          file: seed.file,
          line: seed.line,
          end: seed.end,
          name: parseId(seed.id).name,
        },
        members: c.members.map((m) => ({ id: m.id, ...parseId(m.id) })),
      };
    });
  const t = loadTree(ROOT);
  const classOf = new Map<string, string>();
  for (const s of t.manifest.slices)
    for (const f of s.files) classOf.set(f, sliceClass(s, t.entries));
  const pool = shuffled(
    loadRecords().filter((r) => r.generic && !inLedger.has(r.id)),
    seededRandom(`${BASE_SHA}:d`),
  );
  const generic: typeof pool = [];
  for (const cls of ['go', 'frontend', 'test']) {
    generic.push(...pool.filter((r) => classOf.get(r.file) === cls).slice(0, 4));
  }
  const rest = pool.filter((r) => !generic.includes(r));
  const need = GENERIC - generic.length;
  generic.push(...rest.slice(0, need));
  const spare = rest.slice(need);
  const single = (r: (typeof pool)[number]) => ({
    id: r.id,
    kind: 'generic' as const,
    seed: { id: r.id, file: r.file, line: r.line, end: r.end, name: r.name },
    members: [{ id: r.id, file: r.file, name: r.name }],
  });
  const all = [...clusters, ...generic.map(single)].map((x, i) => ({
    ...x,
    handle: `Q${Math.floor(i / BATCH) + 1}-${String((i % BATCH) + 1).padStart(2, '0')}`,
  }));
  const reserve = spare
    .slice(0, EXTRA)
    .map((r, i) => ({ ...single(r), handle: `Q5-${String(i + 1).padStart(2, '0')}` }));
  return { targets: all, reserve };
}

/** A query breaks the rules when it names the seed or its file; `null` when clean. */
export function rejectReason(q: { plain: string; ident: string }, seed: Seed): string | null {
  const word = (w: string) => new RegExp(`\\b${w.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}\\b`, 'i');
  const stem = basename(seed.file).replace(/\.[^.]+$/, '');
  if (word(seed.name).test(q.plain) || word(stem).test(q.plain))
    return 'plain text names the seed symbol or its file';
  if (q.ident.trim().toLowerCase() === seed.name.toLowerCase())
    return 'identifier equals the seed name';
  return null;
}

const batches = (targets: readonly Target[]): Map<string, Target[]> => {
  const out = new Map<string, Target[]>();
  for (const t of targets)
    out.set(t.handle.split('-')[0], [...(out.get(t.handle.split('-')[0]) ?? []), t]);
  return out;
};

const authoredPath = (b: string) => p808('d', 'authored', `${b}.json`);
const unitFor = (b: string) => ({
  unit: `d:${b}`,
  paths: [rel('d', 'authored', `${b}.json`)],
  model: 'sonnet',
});

function plan(extra: boolean): number {
  if (extra) {
    const { targets, reserve } = readJson<{ targets: Target[]; reserve: Target[] }>(
      p808('d', 'targets.json'),
    );
    writeJson(p808('d', 'targets.json'), {
      targets: [...targets.filter((t) => !t.handle.startsWith('Q5')), ...reserve],
      reserve,
    });
    upsertUnits('d', [unitFor('Q5')]);
    console.log(`dquery: ${reserve.length} reserve targets as d:Q5`);
    return 0;
  }
  const { targets, reserve } = derive();
  writeJson(p808('d', 'targets.json'), { base: BASE_SHA, targets, reserve });
  upsertUnits('d', [...batches(targets).keys()].map(unitFor));
  console.log(
    `dquery: ${targets.length} targets (${targets.filter((t) => t.kind === 'cluster').length} clusters), ${reserve.length} reserve`,
  );
  return 0;
}

interface Authored {
  target: string;
  plain: string;
  ident: string;
}

const readAuthored = (b: string): Authored[] =>
  existsSync(authoredPath(b))
    ? (JSON.parse(readFileSync(authoredPath(b), 'utf8')) as Authored[])
    : [];

function ingest(): number {
  const { targets } = readJson<{ targets: Target[] }>(p808('d', 'targets.json'));
  const queries: Query[] = [];
  const rejected: { handle: string; reason: string }[] = [];
  const dropped: { handle: string; reason: string }[] = [];
  const pendingRewrite: string[] = [];
  for (const [b, list] of batches(targets)) {
    const first = new Map(readAuthored(b).map((a) => [a.target, a]));
    const second = new Map(readAuthored(`${b}r`).map((a) => [a.target, a]));
    if (first.size === 0) continue;
    for (const t of list) {
      let a = first.get(t.handle);
      let why = a ? rejectReason(a, t.seed) : 'no entry';
      if (why) {
        rejected.push({ handle: t.handle, reason: why });
        a = second.get(t.handle);
        if (!a && second.size === 0) {
          pendingRewrite.push(t.handle);
          continue;
        }
        why = a ? rejectReason(a, t.seed) : 'no rewrite';
      }
      if (why || !a) {
        dropped.push({ handle: t.handle, reason: why ?? 'missing' });
        continue;
      }
      queries.push({
        target: t.handle,
        kind: t.kind,
        members: t.members,
        plain: a.plain,
        ident: a.ident,
      });
    }
  }
  writeJson(p808('d', 'rejects.json'), { rejected, dropped, pendingRewrite });
  if (pendingRewrite.length > 0) {
    const bs = [...new Set(pendingRewrite.map((h) => h.split('-')[0]))];
    upsertUnits(
      'd',
      bs.map((b) => unitFor(`${b}r`)),
    );
    console.log(
      `dquery: ${pendingRewrite.length} rejected; run rewrite units ${bs.map((b) => `d:${b}r`).join(', ')} then --ingest again`,
    );
    return 0;
  }
  writeJson(p808('d', 'queries.json'), { base: BASE_SHA, queries });
  console.log(
    `dquery: ${queries.length} targets survive (${queries.length * 2} queries), ${rejected.length} rejected, ${dropped.length} dropped`,
  );
  if (queries.length < FLOOR)
    console.log(`dquery: below floor ${FLOOR}: run --plan-extra, author d:Q5, --ingest`);
  return 0;
}

function main(): number {
  const { values: o } = parseArgs({
    options: {
      plan: { type: 'boolean', default: false },
      'plan-extra': { type: 'boolean', default: false },
      ingest: { type: 'boolean', default: false },
    },
  });
  if (o.plan) return plan(false);
  if (o['plan-extra']) return plan(true);
  if (o.ingest) return ingest();
  console.error('usage: dquery.ts --plan | --plan-extra | --ingest');
  return 2;
}

if (import.meta.main) process.exit(main());
