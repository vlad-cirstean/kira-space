#!/usr/bin/env bun
/**
 * Token accounting for the map-value experiments, from agent JSONL (de-duplicated by message id).
 *   bun scripts/dedup/usage.ts --log --exp <x> --unit <u> --agent <id> [--discarded]
 *   bun scripts/dedup/usage.ts --sum [--exp <x>]
 *   bun scripts/dedup/usage.ts --audit <id> --forbid <regex>...
 * `--sum` exits 3 when phase fresh reaches the budget, 4 when `--exp` reached its cap.
 */
import { appendFileSync, existsSync, mkdirSync, readdirSync, readFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { dirname, join } from 'node:path';
import { parseArgs } from 'node:util';
import { dataPath, ROOT, readJson } from './config';

export interface Spend {
  exp: string;
  unit: string;
  agent: string;
  model: string;
  fresh: number;
  total: number;
  steps: number;
  seconds: number;
  discarded?: boolean;
}

interface Line {
  timestamp?: string;
  message?: {
    id?: string;
    model?: string;
    usage?: Record<string, number>;
    content?: { type: string }[] | string;
  };
}

const SPEND = dataPath(ROOT, 'p808', 'spend.jsonl');
const BUDGET = dataPath(ROOT, 'p808', 'budget.json');
const PROJECTS = join(homedir(), '.claude', 'projects');

export function findAgentFile(id: string, base: string = PROJECTS): string | null {
  const walk = (dir: string): string | null => {
    for (const e of readdirSync(dir, { withFileTypes: true })) {
      const p = join(dir, e.name);
      if (e.isDirectory()) {
        const hit = walk(p);
        if (hit) return hit;
      } else if (e.name === `agent-${id}.jsonl`) return p;
    }
    return null;
  };
  return existsSync(base) ? walk(base) : null;
}

/** Sums usage of one agent file; the last line of a repeated message id wins. */
export function sumUsage(text: string): Omit<Spend, 'exp' | 'unit' | 'agent'> {
  const byId = new Map<string, Line>();
  let first = '';
  let last = '';
  let anon = 0;
  for (const raw of text.split('\n')) {
    if (!raw.trim()) continue;
    const l = JSON.parse(raw) as Line;
    if (l.timestamp) {
      first ||= l.timestamp;
      last = l.timestamp;
    }
    if (l.message?.usage) byId.set(l.message.id ?? `anon-${anon++}`, l);
  }
  let fresh = 0;
  let total = 0;
  let steps = 0;
  let model = '';
  for (const l of byId.values()) {
    const u = l.message?.usage ?? {};
    const f = (u.input_tokens ?? 0) + (u.cache_creation_input_tokens ?? 0) + (u.output_tokens ?? 0);
    fresh += f;
    total += f + (u.cache_read_input_tokens ?? 0);
    model = l.message?.model ?? model;
    if (Array.isArray(l.message?.content))
      steps += l.message.content.filter((c) => c.type === 'tool_use').length;
  }
  const seconds = first && last ? Math.round((Date.parse(last) - Date.parse(first)) / 1000) : 0;
  return { model, fresh, total, steps, seconds };
}

export function readSpend(): Spend[] {
  if (!existsSync(SPEND)) return [];
  return readFileSync(SPEND, 'utf8')
    .split('\n')
    .filter(Boolean)
    .map((l) => JSON.parse(l) as Spend);
}

function sums(): {
  by: Map<string, { fresh: number; total: number }>;
  fresh: number;
  total: number;
} {
  const by = new Map<string, { fresh: number; total: number }>();
  let fresh = 0;
  let total = 0;
  for (const s of readSpend()) {
    const cur = by.get(s.exp) ?? { fresh: 0, total: 0 };
    cur.fresh += s.fresh;
    cur.total += s.total;
    by.set(s.exp, cur);
    fresh += s.fresh;
    total += s.total;
  }
  return { by, fresh, total };
}

function main(): number {
  const { values: o, positionals } = parseArgs({
    options: {
      log: { type: 'boolean', default: false },
      sum: { type: 'boolean', default: false },
      audit: { type: 'string' },
      forbid: { type: 'string', multiple: true },
      exp: { type: 'string' },
      unit: { type: 'string' },
      agent: { type: 'string' },
      discarded: { type: 'boolean', default: false },
    },
    allowPositionals: true,
  });
  if (o.log) {
    if (!o.exp || !o.unit || !o.agent) {
      console.error('usage: --log needs --exp --unit --agent');
      return 2;
    }
    const file = findAgentFile(o.agent);
    if (!file) {
      console.error(`usage: no agent-${o.agent}.jsonl under ${PROJECTS}`);
      return 1;
    }
    const row: Spend = {
      exp: o.exp,
      unit: o.unit,
      agent: o.agent,
      ...sumUsage(readFileSync(file, 'utf8')),
      ...(o.discarded ? { discarded: true } : {}),
    };
    mkdirSync(dirname(SPEND), { recursive: true });
    appendFileSync(SPEND, `${JSON.stringify(row)}\n`);
    console.log(JSON.stringify(row));
    return 0;
  }
  if (o.audit) {
    const file = findAgentFile(o.audit);
    if (!file) {
      console.error(`usage: no agent-${o.audit}.jsonl`);
      return 1;
    }
    const text = readFileSync(file, 'utf8');
    const res = [...(o.forbid ?? []), ...positionals].map((p) => new RegExp(p));
    const hits = res.filter((re) => re.test(text));
    for (const re of hits) console.error(`audit: forbidden ${re} found in ${file}`);
    return hits.length > 0 ? 1 : 0;
  }
  if (o.sum) {
    const budget = readJson<{ phase: number; caps: Record<string, number> }>(BUDGET);
    const s = sums();
    for (const [exp, v] of [...s.by].sort(([a], [b]) => (a < b ? -1 : 1))) {
      console.log(`${exp}: fresh ${v.fresh} total ${v.total} cap ${budget.caps[exp] ?? '-'}`);
    }
    console.log(`phase: fresh ${s.fresh} total ${s.total} cap ${budget.phase}`);
    if (s.fresh >= budget.phase) return 3;
    if (o.exp && (s.by.get(o.exp)?.fresh ?? 0) >= (budget.caps[o.exp] ?? Number.POSITIVE_INFINITY))
      return 4;
    return 0;
  }
  console.error('usage: pass --log, --sum or --audit');
  return 2;
}

if (import.meta.main) process.exit(main());
