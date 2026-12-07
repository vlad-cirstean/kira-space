#!/usr/bin/env bun
/**
 * Token accounting for the map-value experiments, from agent JSONL (de-duplicated by message id).
 *   bun scripts/dedup/usage.ts --log --exp <x> --unit <u> (--agent <id> | --transcript <file>...)
 * [--discarded]
 *   bun scripts/dedup/usage.ts --sum [--exp <x>]
 *   bun scripts/dedup/usage.ts --audit <id> --forbid <regex>...
 *   bun scripts/dedup/usage.ts --audit-exp <x> --transcript <file>...
 * `--transcript` takes subagent transcript files (JSONL, `agent-<id>.jsonl` or an output_file); one
 * spend line per file. `--sum` exits 3 when phase fresh reaches the budget, 4 when `--exp` reached
 * its cap. `--audit-exp` applies the experiment's forbidden patterns (agent text, tool inputs and
 * tool results only, never injected context) and
 * requires a real `codegraph_explore` call on the experiment's project path; exit 1 on a problem.
 */
import { appendFileSync, existsSync, mkdirSync, readdirSync, readFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { basename, dirname, join } from 'node:path';
import { parseArgs } from 'node:util';
import { dataPath, ROOT, readJson } from './config';
import { FORBIDDEN, REQUIRE_PROJECT } from './p808common';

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

interface ToolUse {
  type: string;
  id?: string;
  name?: string;
  input?: unknown;
}

/** tool_use blocks per message id, merged across the lines that share the id (one line per content
 * block) and de-duplicated by block id; a block without an id falls back to its serialised form. */
function toolUsesById(text: string): Map<string, ToolUse[]> {
  const byId = new Map<string, Map<string, ToolUse>>();
  let anon = 0;
  for (const raw of text.split('\n')) {
    if (!raw.trim()) continue;
    const l = JSON.parse(raw) as Line;
    if (!Array.isArray(l.message?.content)) continue;
    const key = l.message.id ?? `anon-${anon++}`;
    const blocks = byId.get(key) ?? new Map<string, ToolUse>();
    for (const c of l.message.content as ToolUse[])
      if (c.type === 'tool_use') blocks.set(c.id ?? JSON.stringify(c), c);
    byId.set(key, blocks);
  }
  return new Map([...byId].map(([k, v]) => [k, [...v.values()]]));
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

/** Sums usage of one agent file; the last usage line of a repeated message id wins. Steps count
 * the distinct tool_use blocks of all lines of an id. */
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
  }
  for (const blocks of toolUsesById(text).values()) steps += blocks.length;
  const seconds = first && last ? Math.round((Date.parse(last) - Date.parse(first)) / 1000) : 0;
  return { model, fresh, total, steps, seconds };
}

/** Tool calls of the transcript whose serialised input matches `re` (merged per message id).
 * */
export function toolCalls(
  text: string,
  re: RegExp,
  name?: RegExp,
): { name: string; input: string }[] {
  return [...toolUsesById(text).values()]
    .flat()
    .filter((c) => !name || name.test(c.name ?? ''))
    .map((c) => ({ name: c.name ?? '', input: JSON.stringify(c.input ?? {}) }))
    .filter((c) => re.test(c.input));
}

/** Text the agent touched: its own text, tool_use inputs and tool_result contents. Injected context
 * (system, attachments, user prompt) is excluded: Claude Code puts CLAUDE.md prose there. */
export function touchedText(text: string): string {
  type Part = {
    type: string;
    text?: string;
    input?: unknown;
    content?: string | { text?: string }[];
  };
  const out: string[] = [];
  for (const raw of text.split('\n')) {
    if (!raw.trim()) continue;
    const content = (JSON.parse(raw) as Line).message?.content;
    if (!Array.isArray(content)) continue;
    for (const c of content as Part[]) {
      if (c.type === 'text' && c.text) out.push(c.text);
      else if (c.type === 'tool_use') out.push(JSON.stringify(c.input ?? {}));
      else if (c.type === 'tool_result')
        out.push(
          typeof c.content === 'string'
            ? c.content
            : (c.content ?? []).map((x) => x.text ?? '').join('\n'),
        );
    }
  }
  return out.join('\n');
}

/** Problems of a transcript for one experiment: forbidden text, missing or misdirected discovery.
 * */
export function auditProblems(text: string, exp: string): string[] {
  const body = touchedText(text);
  const out = (FORBIDDEN[exp] ?? [])
    .filter((p) => new RegExp(p).test(body))
    .map((p) => `forbidden ${p}`);
  const explore = toolCalls(text, /./, /codegraph_explore/);
  if (explore.length === 0) out.push('no codegraph_explore call');
  const want = REQUIRE_PROJECT[exp];
  const bad = want ? explore.filter((c) => !c.input.includes(want)) : [];
  if (bad.length > 0)
    out.push(`${bad.length} codegraph_explore call(s) without projectPath ${want}`);
  return out;
}

export function readSpend(): Spend[] {
  if (!existsSync(SPEND)) return [];
  return readFileSync(SPEND, 'utf8')
    .split('\n')
    .filter(Boolean)
    .map((l) => JSON.parse(l) as Spend);
}

/** Fresh and total tokens per experiment, from the spend log. */
export function spendByExp(): Map<string, { fresh: number; total: number }> {
  const by = new Map<string, { fresh: number; total: number }>();
  for (const s of readSpend()) {
    const cur = by.get(s.exp) ?? { fresh: 0, total: 0 };
    cur.fresh += s.fresh;
    cur.total += s.total;
    by.set(s.exp, cur);
  }
  return by;
}

function sums(): {
  by: Map<string, { fresh: number; total: number }>;
  fresh: number;
  total: number;
} {
  const by = spendByExp();
  const all = [...by.values()];
  return {
    by,
    fresh: all.reduce((a, v) => a + v.fresh, 0),
    total: all.reduce((a, v) => a + v.total, 0),
  };
}

interface Opts {
  log?: boolean;
  sum?: boolean;
  audit?: string;
  forbid?: string[];
  exp?: string;
  unit?: string;
  agent?: string;
  transcript?: string[];
  'audit-exp'?: string;
  discarded?: boolean;
}

function logSpend(o: Opts): number {
  const files = (o.transcript ?? []).map((f) => ({
    file: f,
    agent: basename(f).replace(/^agent-|\.jsonl$/g, ''),
  }));
  if (o.agent) {
    const file = findAgentFile(o.agent);
    if (!file) {
      console.error(`usage: no agent-${o.agent}.jsonl under ${PROJECTS}`);
      return 1;
    }
    files.push({ file, agent: o.agent });
  }
  if (!o.exp || !o.unit || files.length === 0) {
    console.error('usage: --log needs --exp --unit and --agent or --transcript');
    return 2;
  }
  mkdirSync(dirname(SPEND), { recursive: true });
  for (const f of files) {
    const row: Spend = {
      exp: o.exp,
      unit: o.unit,
      agent: f.agent,
      ...sumUsage(readFileSync(f.file, 'utf8')),
      ...(o.discarded ? { discarded: true } : {}),
    };
    appendFileSync(SPEND, `${JSON.stringify(row)}\n`);
    console.log(JSON.stringify(row));
  }
  return 0;
}

function auditExp(exp: string, files: readonly string[]): number {
  let bad = 0;
  for (const f of files) {
    for (const p of auditProblems(readFileSync(f, 'utf8'), exp)) {
      console.error(`audit: ${f}: ${p}`);
      bad += 1;
    }
  }
  return bad > 0 ? 1 : 0;
}

/** Patterns found in the agent's tool inputs; injected context and prompts never count. */
export function forbiddenIn(text: string, patterns: readonly string[]): RegExp[] {
  return patterns.map((p) => new RegExp(p)).filter((re) => toolCalls(text, re).length > 0);
}

function auditId(id: string, patterns: readonly string[]): number {
  const file = findAgentFile(id);
  if (!file) {
    console.error(`usage: no agent-${id}.jsonl`);
    return 1;
  }
  const text = readFileSync(file, 'utf8');
  const hits = forbiddenIn(text, patterns);
  for (const re of hits) console.error(`audit: forbidden ${re} found in ${file}`);
  return hits.length > 0 ? 1 : 0;
}

function summarize(exp: string | undefined): number {
  const budget = readJson<{ phase: number; caps: Record<string, number> }>(BUDGET);
  const s = sums();
  for (const [name, v] of [...s.by].sort(([a], [b]) => (a < b ? -1 : 1))) {
    console.log(`${name}: fresh ${v.fresh} total ${v.total} cap ${budget.caps[name] ?? '-'}`);
  }
  console.log(`phase: fresh ${s.fresh} total ${s.total} cap ${budget.phase}`);
  if (s.fresh >= budget.phase) return 3;
  const used = exp ? (s.by.get(exp)?.fresh ?? 0) : 0;
  return exp && used >= (budget.caps[exp] ?? Number.POSITIVE_INFINITY) ? 4 : 0;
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
      transcript: { type: 'string', multiple: true },
      'audit-exp': { type: 'string' },
      discarded: { type: 'boolean', default: false },
    },
    allowPositionals: true,
  });
  if (o.log) return logSpend(o);
  if (o['audit-exp']) return auditExp(o['audit-exp'], o.transcript ?? []);
  if (o.audit) return auditId(o.audit, [...(o.forbid ?? []), ...positionals]);
  if (o.sum) return summarize(o.exp);
  console.error('usage: pass --log, --sum, --audit or --audit-exp');
  return 2;
}

if (import.meta.main) process.exit(main());
