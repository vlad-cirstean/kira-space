#!/usr/bin/env bun
/**
 * Map-building runner: Opus agents label index rows, one unit unfinished, resumable from disk and
 * git. Orchestrator loop: `--next`, spawn the agent on the printed prompt, `--check`, `--ingest`,
 * commit the printed line. See docs/DEV_ENVIRONMENT.md "Capability index".
 *   bun run dup:map:run --plan [--scope all|prefiltered] [--max-cards N] [--ref S013,T010]
 *     [--force]
 *   bun run dup:map:run --plan-flows [--max-cards N] [--force]
 *   bun run dup:map:run --plan-close
 *   bun run dup:map:run --add tune
 *   bun run dup:map:run --next [--unit <id>] | --list | --status
 *   bun run dup:map:run --check <unit>
 *   bun run dup:map:run --ingest <unit> (--agent <id> | --transcript <agent jsonl>)
 *   bun run dup:map:run --sample <n> [--unit <id>]
 * `--dir <index dir>` points every step at another index (scratch runs).
 */
import type { Database } from 'bun:sqlite';
import { appendFileSync, existsSync, mkdirSync, readFileSync, rmSync } from 'node:fs';
import { basename, join, resolve } from 'node:path';
import { parseArgs } from 'node:util';
import {
  applyProposals,
  CAP_BYTES,
  defaultDir,
  type Index,
  oneLine,
  readIndex,
  readLines,
  rowKeys,
  serialize,
  totalBytes,
  writeIndex,
} from './capindex';
import { type CardUnit, type FlowCardUnit, renderCards, resolveKeys } from './cards';
import {
  byCodepoint,
  CLOSE_QUEUE,
  DOMAIN_NOUNS,
  dataPath,
  git,
  ROOT,
  readBlobs,
  readJson,
  seededRandom,
  shuffled,
  TOOL_DIR,
  tryJson,
  writeJson,
} from './config';
import { classify } from './files';
import { flowHash } from './flows';
import type { Manifest } from './manifest';
import { promptTemplate, render, WORKTREES, writeText } from './p808common';
import {
  type InventoryRecord,
  KINDS_FOR_SKELETON,
  loadVocabulary,
  parseLabel,
  termSets,
  type Vocabulary,
} from './schema';
import { openIndex, type SkeletonUnit } from './skeleton';
import { bodyHash, changedRanges, runCg } from './stale';
import { findAgentFile, sumUsage, toolCalls, touchedText } from './usage';
import { splitWords } from './words';

export type Kind =
  | 'ref'
  | 'map'
  | 'flow'
  | 'tune'
  | 'close'
  | 'judge'
  | 'refute'
  | 'survey'
  | 'feature';

export interface PlanUnit {
  unit: string;
  kind: Kind;
  /** Index row keys (`file#symbol~n`), or skeleton ids for `ref`. Flow cards are their entry key;
   * inside a `close` unit they carry the `flow:` prefix. */
  cards: string[];
  files: string[];
  chapter?: string;
}

export interface SpendLine {
  unit: string;
  kind: Kind;
  chapter: string;
  model: string;
  agent: string;
  fresh: number;
  total: number;
  steps: number;
  seconds: number;
  cards: number;
  discarded?: boolean;
}

export interface Budget {
  total: number;
  kinds: Record<string, number>;
  close: { cap: number; batch: number };
}

interface CardMeta extends CardUnit {
  n: number;
  /** Flow card: `key` is the entry, `hash` the flow hash, `memberKeys` its members. */
  memberKeys?: string[];
}

const FLOW_PREFIX = 'flow:';
const isFlowCard = (u: PlanUnit, key: string) => u.kind === 'flow' || key.startsWith(FLOW_PREFIX);
const bareKey = (k: string) => (k.startsWith(FLOW_PREFIX) ? k.slice(FLOW_PREFIX.length) : k);
const fileOfCard = (k: string) => bareKey(k).slice(0, bareKey(k).indexOf('#'));

export interface Compact {
  i: number;
  g: 0 | 1;
  l: string;
  b: string;
  p: string | null;
}

const CARDS_PER_UNIT = 380;
const FLOW_CARDS_PER_UNIT = 190;
/** A flow card costs 1.5 symbol cards against `close.batch`. */
const FLOW_WEIGHT = 1.5;
/** `DEDUP_SPEND` redirects plan, spend log and budget (scratch runs). */
export const SPEND_DIR = process.env.DEDUP_SPEND ?? dataPath(ROOT, 'spend');
const PLAN = join(SPEND_DIR, 'units.json');
export const SPEND = join(SPEND_DIR, 'index.jsonl');
const BUDGET = join(SPEND_DIR, 'budget.json');
export const RUNS = process.env.DEDUP_RUNS ?? join(WORKTREES, 'index-runs');
const BASE_TREE = join(WORKTREES, 'base');

const unitDir = (unit: string) => join(RUNS, unit);
export const chapterName = () => git(['branch', '--show-current']).trim() || 'detached';

const readPlan = (): PlanUnit[] => (existsSync(PLAN) ? readJson<PlanUnit[]>(PLAN) : []);
export const readBudget = (): Budget => readJson<Budget>(BUDGET);

export function readSpend(): SpendLine[] {
  if (!existsSync(SPEND)) return [];
  return readFileSync(SPEND, 'utf8')
    .split('\n')
    .filter(Boolean)
    .map((l) => JSON.parse(l) as SpendLine);
}

/** Fresh tokens per kind and in all, over every spend line (discarded runs cost too). */
export function sumFresh(spend: readonly SpendLine[], chapter: string) {
  const kinds = new Map<string, number>();
  let total = 0;
  let closeHere = 0;
  for (const s of spend) {
    total += s.fresh;
    kinds.set(s.kind, (kinds.get(s.kind) ?? 0) + s.fresh);
    if (s.kind === 'close' && s.chapter === chapter) closeHere += s.fresh;
  }
  return { total, kinds, closeHere };
}

/** CLI flags every unit-driven command (`next`, `check`, `ingest`, `status`) takes. */
export const UNIT_OPTIONS = {
  next: { type: 'boolean', default: false },
  unit: { type: 'string' },
  check: { type: 'string' },
  ingest: { type: 'string' },
  agent: { type: 'string' },
  transcript: { type: 'string' },
  status: { type: 'boolean', default: false },
} as const;

/** Stop message when a total or per-kind spend cap blocks a unit of `kind`; with `projected`
 * the check is whether that cost would pass a cap, else whether one is already reached. */
export function capStop(
  kind: string,
  sums: ReturnType<typeof sumFresh>,
  budget: Budget,
  projected = 0,
): string | undefined {
  const cap = budget.kinds[kind];
  const sum = sums.kinds.get(kind) ?? 0;
  const over = (v: number, max: number) => (projected > 0 ? v + projected > max : v >= max);
  if (!over(sums.total, budget.total) && (cap === undefined || !over(sum, cap))) return undefined;
  const verb = projected > 0 ? `would pass a cap (projected ${projected})` : 'spend cap reached';
  return `next: ${verb}: total ${sums.total}/${budget.total}, ${kind} ${sum}${cap === undefined ? '' : `/${cap}`}`;
}

/** `check` for a unit whose output a caller validates; exit code 0 ok, 1 problems, 2 missing. */
export function checkOutput(
  unit: string,
  out: string,
  known: boolean,
  problemsOf: (text: string) => string[],
): number {
  if (!known || !existsSync(out)) {
    console.error(`check: no unit ${unit} or no ${out}`);
    return 2;
  }
  const problems = problemsOf(readFileSync(out, 'utf8'));
  for (const p of problems.slice(0, 30)) console.error(`check: ${p}`);
  if (problems.length > 0) return 1;
  console.log(`check: ${unit} ok`);
  return 0;
}

/** Opens an ingest, audits the transcript and validates the output; a rejected run is
 * discarded and its exit code returned. */
export function vetIngest<U extends { unit: string; kind: Kind; cards: readonly unknown[] }>(
  units: readonly U[],
  unit: string,
  transcript: string,
  project: string,
  outputProblems: (u: U, text: string) => string[],
  extra: (text: string, fresh: number) => string[] = () => [],
) {
  const run = openIngest(units, unit, transcript);
  if (typeof run === 'number') return run;
  const out = join(run.d, 'out.jsonl');
  const problems = [
    ...auditTranscript(run.text, out, project, run.u.kind),
    ...extra(run.text, run.usage.fresh),
    ...(existsSync(out) ? outputProblems(run.u, readFileSync(out, 'utf8')) : ['no output file']),
  ];
  mkdirSync(SPEND_DIR, { recursive: true });
  if (problems.length > 0) return discardRun(run.line, out, unit, problems);
  return { ...run, out };
}

/** Ingest rejection: the run's spend still counts, the output goes, the unit stays pending. */
export function discardRun(
  line: SpendLine,
  out: string,
  unit: string,
  why: readonly string[],
): number {
  appendFileSync(SPEND, `${JSON.stringify({ ...line, discarded: true })}\n`);
  rmSync(out, { force: true });
  for (const p of why.slice(0, 20)) console.error(`ingest: ${p}`);
  console.error(`ingest: ${unit} discarded; it stays pending, spend ${line.fresh} fresh counted`);
  return 1;
}

/** First unit without a kept spend line. */
export function pendingUnits(plan: readonly PlanUnit[], spend: readonly SpendLine[]): PlanUnit[] {
  const done = new Set(spend.filter((s) => !s.discarded).map((s) => s.unit));
  return plan.filter((u) => !done.has(u.unit));
}

const dirOfKey = (k: string) => fileOfCard(k).split('/').slice(0, -1).join('/');

/** Units of about `size` (380) cards in path order; a directory moves whole to the next unit once
 * the current one holds half its size and the directory would not fit. */
export function groupByDir(keys: readonly string[], size = CARDS_PER_UNIT): string[][] {
  const groups: string[][] = [];
  for (const k of keys) {
    const last = groups[groups.length - 1];
    if (last && dirOfKey(last[0]) === dirOfKey(k)) last.push(k);
    else groups.push([k]);
  }
  const out: string[][] = [];
  let cur: string[] = [];
  for (const g of groups) {
    if (cur.length >= size / 2 && cur.length + g.length > size) {
      out.push(cur);
      cur = [];
    }
    for (const k of g) {
      if (cur.length >= size) {
        out.push(cur);
        cur = [];
      }
      cur.push(k);
    }
  }
  if (cur.length > 0) out.push(cur);
  return out;
}

function sourceOf(tree: string) {
  const db = openIndex(join(tree, '.codegraph', 'codegraph.db'), { strict: true });
  const cache = new Map<string, string[]>();
  const lines = (file: string) => {
    if (!cache.has(file)) cache.set(file, readLines(tree, file));
    return cache.get(file) as string[];
  };
  return { db, lines };
}

export type DropReason = 'short' | 'fileKind' | 'testFunc' | 'domain';

export interface UnitFacts {
  file: string;
  name: string;
  kind: string;
  lines: number;
  /** Distinct files calling the unit. */
  fanIn: number;
}

export const GO_TEST_FUNC = /^(Test|Benchmark|Fuzz|Example)/;

/** Why the prefilter drops a unit; null when it stays. Go test funcs stay stubs (names are
 * descriptive sentences, FTS reaches them). */
export function dropReason(f: UnitFacts): DropReason | null {
  if (f.lines < 3) return 'short';
  if (['file', 'sql-file', 'css-file', 'ci-job'].includes(f.kind)) return 'fileKind';
  if (f.file.endsWith('_test.go') && GO_TEST_FUNC.test(f.name)) return 'testFunc';
  if (f.fanIn < 2 && splitWords(f.name).some((w) => DOMAIN_NOUNS.has(w))) return 'domain';
  return null;
}

/** Number of distinct files with a `calls` edge to the unit at (file, name, line). */
export function fanInOf(db: Database) {
  const q = db.query(
    "select count(distinct s.file_path) c from edges e join nodes t on t.id = e.target join nodes s on s.id = e.source where e.kind = 'calls' and t.file_path = ? and t.name = ? and t.start_line = ?",
  );
  return (file: string, name: string, line: number): number =>
    (q.get(file, name, line) as { c: number } | null)?.c ?? 0;
}

export interface Scope {
  scope: string;
  maxCards: number | null;
  eligible: number;
  chosen: number;
  dropped: Record<string, number>;
}

/** Rows of the prefiltered scope, ranked by shared use then size, cut to `maxCards`. */
function prefilter(
  keys: readonly string[],
  maxCards: number,
): { keys: string[]; eligible: number; dropped: Record<string, number> } {
  const { db, lines } = sourceOf(ROOT);
  const units = resolveKeys(keys, db, lines);
  const fanIn = fanInOf(db);
  const dropped: Record<string, number> = {
    short: 0,
    fileKind: 0,
    testFunc: 0,
    domain: 0,
    unresolved: 0,
  };
  const ranked = units.flatMap((u) => {
    if (!u) {
      dropped.unresolved += 1;
      return [];
    }
    const size = u.end - u.line + 1;
    const files = fanIn(u.file, u.name, u.line);
    const why = dropReason({ file: u.file, name: u.name, kind: u.kind, lines: size, fanIn: files });
    if (why) {
      dropped[why] += 1;
      return [];
    }
    const domain = splitWords(u.name).some((w) => DOMAIN_NOUNS.has(w));
    return [{ key: u.key, files, domain, lines: size }];
  });
  ranked.sort(
    (a, b) =>
      b.files - a.files ||
      Number(a.domain) - Number(b.domain) ||
      b.lines - a.lines ||
      (a.key < b.key ? -1 : 1),
  );
  db.close();
  const kept = ranked.slice(0, maxCards).map((r) => r.key);
  dropped.cut = ranked.length - kept.length;
  return { keys: kept, eligible: ranked.length, dropped };
}

type CardKind = 'map' | 'flow';
const PREFIX: Record<CardKind, string> = { map: 'M', flow: 'F' };
const unitNumber = (unit: string, prefix: string): number =>
  unit.startsWith(prefix) ? Number(unit.slice(1)) || 0 : 0;

/** Units of `kind` with a kept spend line stay; fresh units number from the highest `M<n>` (`F<n>`
 * for flows) among those, the spend log (discarded runs too) and rendered old units, so neither a
 * spend line nor a stale `$DEDUP_RUNS` dir ever meets a different unit. */
export function mergePlan(
  old: readonly PlanUnit[],
  spend: readonly SpendLine[],
  fresh: readonly PlanUnit[],
  rendered: (unit: string) => boolean = () => false,
  kind: CardKind = 'map',
): PlanUnit[] {
  const prefix = PREFIX[kind];
  const kept = new Set(spend.filter((s) => !s.discarded).map((s) => s.unit));
  const stay = old.filter((u) => u.kind !== kind || kept.has(u.unit));
  const top = Math.max(
    0,
    ...stay.map((u) => unitNumber(u.unit, prefix)),
    ...old.filter((u) => rendered(u.unit)).map((u) => unitNumber(u.unit, prefix)),
    ...spend.map((s) => unitNumber(s.unit, prefix)),
  );
  return [
    ...stay,
    ...fresh.map((u, i) => ({ ...u, unit: `${prefix}${String(top + i + 1).padStart(3, '0')}` })),
  ];
}

/** Units of `kind` rendered (`prompt.md` present), no spend line yet: an agent may be running. */
export function unfinished(
  plan0: readonly PlanUnit[],
  spend: readonly SpendLine[],
  rendered: (unit: string) => boolean,
  kind: CardKind = 'map',
): PlanUnit[] {
  const seen = new Set(spend.map((s) => s.unit));
  return plan0.filter((u) => u.kind === kind && !seen.has(u.unit) && rendered(u.unit));
}

/** Entry keys of the flows an agent should label: composed flows with a stub entry, prod before
 * test helpers, mostly-stub members before labelled ones. Go test funcs stay composed. */
export function rankFlows(index: Pick<Index, 'rows' | 'flows'>): string[] {
  const keys = rowKeys(index.rows);
  const row = new Map(keys.map((k, i) => [k, index.rows[i]]));
  const tiers: string[][] = [[], [], [], []];
  for (const f of index.flows) {
    const e = row.get(f.entry);
    if (f.src !== 'c' || !e || e.label !== '-') continue;
    if (e.file.endsWith('_test.go') && GO_TEST_FUNC.test(e.symbol)) continue;
    const test = classify(e.file, null, new Set()).class === 'test';
    const stubs = f.members.filter((m) => row.get(m)?.label === '-').length;
    tiers[(test ? 1 : 0) + (stubs * 2 > f.members.length ? 0 : 2)].push(f.entry);
  }
  return tiers.flatMap((t) => t.sort(byCodepoint));
}

function planFlows(o: { max?: number; force: boolean; dir: string }): number {
  const spend = readSpend();
  if (spend.some((s) => s.kind === 'flow') && !o.force) {
    console.error('plan-flows: flow spend lines exist; pass --force to re-plan');
    return 2;
  }
  const rendered = (u: string) => existsSync(join(unitDir(u), 'prompt.md'));
  const stuck = unfinished(readPlan(), spend, rendered, 'flow');
  if (stuck.length > 0 && !o.force) {
    console.error(
      `plan-flows: unit unfinished (${stuck.map((u) => u.unit).join(', ')}); finish it`,
    );
    return 2;
  }
  const ranked = rankFlows(readIndex(o.dir).index);
  const chosen = ranked.slice(0, o.max);
  const units: PlanUnit[] = groupByDir(chosen, FLOW_CARDS_PER_UNIT).map((cards) => ({
    unit: 'F001',
    kind: 'flow',
    cards,
    files: [...new Set(cards.map(fileOfCard))],
  }));
  writeJson(PLAN, mergePlan(readPlan(), spend, units, rendered, 'flow'));
  console.log(
    `plan-flows: ${units.length} units, ${chosen.length} cards of ${ranked.length} eligible flows`,
  );
  return 0;
}

function plan(o: {
  scope: string;
  max?: number;
  ref?: string;
  force: boolean;
  dir: string;
}): number {
  const spend = readSpend();
  if (spend.length > 0 && !o.force) {
    console.error('plan: spend lines exist; pass --force to replace the plan');
    return 2;
  }
  const units: PlanUnit[] = [];
  let scope: Scope | undefined;
  if (o.ref) {
    const m = readJson<Manifest>(dataPath(ROOT, 'manifest.json'));
    for (const id of o.ref.split(',')) {
      const slice = m.slices.find((s) => s.id === id);
      if (!slice) throw new Error(`no slice ${id}`);
      const sk = readJson<SkeletonUnit[]>(dataPath(ROOT, 'skeleton', `${id}.json`));
      units.push({ unit: `R-${id}`, kind: 'ref', cards: sk.map((u) => u.id), files: slice.files });
    }
  } else {
    const stuck = unfinished(readPlan(), spend, (u) => existsSync(join(unitDir(u), 'prompt.md')));
    if (stuck.length > 0 && !o.force) {
      console.error(`plan: unit unfinished (${stuck.map((u) => u.unit).join(', ')}); finish it`);
      return 2;
    }
    const rows = readIndex(o.dir).index.rows;
    const keys = rowKeys(rows).filter((_, i) => rows[i].label === '-');
    const pre = o.scope === 'prefiltered' ? prefilter(keys, o.max ?? keys.length) : null;
    const chosen = pre ? pre.keys : keys.slice(0, o.max);
    scope = {
      scope: o.scope,
      maxCards: o.max ?? null,
      eligible: pre?.eligible ?? keys.length,
      chosen: chosen.length,
      dropped: pre?.dropped ?? { cut: keys.length - chosen.length },
    };
    const order = new Map(keys.map((k, i) => [k, i]));
    chosen.sort((a, b) => (order.get(a) as number) - (order.get(b) as number));
    groupByDir(chosen).forEach((cards, i) => {
      units.push({
        unit: `M${String(i + 1).padStart(3, '0')}`,
        kind: 'map',
        cards,
        files: [...new Set(cards.map((k) => k.slice(0, k.indexOf('#'))))],
      });
    });
  }
  const old = readPlan();
  const merged = o.ref
    ? [...old.filter((u) => !units.some((n) => n.unit === u.unit)), ...units]
    : mergePlan(old, spend, units, (u) => existsSync(join(unitDir(u), 'prompt.md')));
  writeJson(PLAN, merged);
  if (scope) writeJson(join(SPEND_DIR, 'scope.json'), scope);
  const cards = units.reduce((n, u) => n + u.cards.length, 0);
  console.log(`plan: ${units.length} units, ${cards} cards (${o.ref ? 'ref' : o.scope})`);
  if (scope)
    console.log(`plan: eligible ${scope.eligible}, dropped ${JSON.stringify(scope.dropped)}`);
  return 0;
}

interface Baseline {
  hash: string;
  src: string;
}

interface Base {
  rows: Map<string, Baseline>;
  /** Entry key to member keys (space-joined) of the flows at the commit. */
  flows: Map<string, string>;
}

/** Index rows and flows at a commit, read from a throwaway `git archive` extract. */
function baseRows(base: string): Base {
  const tmp = join(RUNS, 'close-base');
  rmSync(tmp, { recursive: true, force: true });
  mkdirSync(tmp, { recursive: true });
  const rel = 'scripts/dedup/testdata/index';
  const r = Bun.spawnSync(['sh', '-c', `git archive ${base} ${rel} | tar -x -C ${tmp}`], {
    cwd: ROOT,
  });
  const out: Base = { rows: new Map(), flows: new Map() };
  if (r.exitCode !== 0 || !existsSync(join(tmp, rel))) return out;
  const { index } = readIndex(join(tmp, rel));
  rowKeys(index.rows).forEach((k, i) => {
    out.rows.set(k, { hash: index.rows[i].hash, src: index.rows[i].src });
  });
  for (const f of index.flows) out.flows.set(f.entry, f.members.join(' '));
  return out;
}

/** Added lines of the chapter diff that fall inside [line, end] of a file. */
function changedIn(
  hunks: ReturnType<typeof changedRanges>,
  file: string,
  line: number,
  end: number,
): number {
  let n = 0;
  for (const h of hunks) {
    if (h.file !== file || h.nc === 0) continue;
    n += Math.max(0, Math.min(end, h.ns + h.nc - 1) - Math.max(line, h.ns) + 1);
  }
  return n;
}

/** Flow cards of a close, member count desc: composed flows new since the base whose entry stays a
 * stub, and lowered flows whose member set changed. Without flows at the base nothing is new. */
function closeFlows(
  index: Pick<Index, 'rows' | 'flows'>,
  keys: readonly string[],
  base: Base,
  queued: ReadonlySet<string>,
): string[] {
  if (base.flows.size === 0) {
    console.log('plan-close: no flows at the merge base; no flow cards');
    return [];
  }
  const row = new Map(keys.map((k, i) => [k, index.rows[i]]));
  return index.flows
    .filter((f) => {
      const was = base.flows.get(f.entry);
      const entry = row.get(f.entry);
      if (!entry) return false;
      if (f.src === 'c')
        return (
          was === undefined &&
          entry.label === '-' &&
          !queued.has(f.entry) &&
          !(entry.file.endsWith('_test.go') && GO_TEST_FUNC.test(entry.symbol))
        );
      return (f.src === 'g' || f.src === 'f') && was !== undefined && was !== f.members.join(' ');
    })
    .sort((a, b) => b.members.length - a.members.length || byCodepoint(a.entry, b.entry))
    .map((f) => f.entry);
}

function planClose(dir: string): number {
  const refresh = Bun.spawnSync(['bun', join(TOOL_DIR, 'maprefresh.ts'), '--dir', dir], {
    stdout: 'inherit',
    stderr: 'inherit',
    cwd: ROOT,
  });
  if (refresh.exitCode !== 0) return 1;
  const base = git(['merge-base', 'HEAD', 'origin/main']).trim();
  const old = baseRows(base);
  const { index } = readIndex(dir);
  const keys = rowKeys(index.rows);
  const differs = index.rows.flatMap((r, i) => {
    const was = old.rows.get(keys[i]);
    return !was || was.hash !== r.hash || was.src !== r.src ? [i] : [];
  });
  const { db, lines } = sourceOf(ROOT);
  const units = resolveKeys(
    differs.map((i) => keys[i]),
    db,
    lines,
  );
  db.close();
  const hunks = changedRanges(git(['diff', '-U0', `${base}..HEAD`]));
  const fresh: { key: string; size: number }[] = [];
  const lowered: { key: string; size: number }[] = [];
  differs.forEach((i, k) => {
    const row = index.rows[i];
    const u = units[k];
    if (!u) return;
    const size = u.end - u.line + 1;
    if (row.label === '-' && size >= CLOSE_QUEUE.minNewLines) fresh.push({ key: keys[i], size });
    else if (row.src === 'g' || row.src === 'f') {
      const changed = changedIn(hunks, row.file, u.line, u.end);
      if (changed >= Math.max(CLOSE_QUEUE.minChanged, CLOSE_QUEUE.share * size))
        lowered.push({ key: keys[i], size: changed });
    }
  });
  const byDesc = (a: { size: number }, b: { size: number }) => b.size - a.size;
  const queue = [...fresh.sort(byDesc), ...lowered.sort(byDesc)].map((x) => x.key);
  const batch = readBudget().close.batch;
  const chapter = chapterName();
  const id = `C-${chapter.replace(/[^\w.]+/g, '-')}`;
  const symbols = queue.slice(0, batch);
  const flowQueue = closeFlows(index, keys, old, new Set(symbols));
  const cards = [...symbols];
  let used = symbols.length;
  for (const f of flowQueue) {
    if (used + FLOW_WEIGHT > batch) break;
    cards.push(`${FLOW_PREFIX}${f}`);
    used += FLOW_WEIGHT;
  }
  const rest = readPlan().filter((u) => u.unit !== id);
  if (readSpend().some((s) => s.unit === id && !s.discarded)) {
    console.log(`plan-close: ${id} already ingested`);
    return 0;
  }
  if (cards.length > 0)
    rest.push({
      unit: id,
      kind: 'close',
      chapter,
      cards,
      files: [...new Set(cards.map(fileOfCard))],
    });
  writeJson(PLAN, rest);
  console.log(
    `plan-close: ${fresh.length} new, ${lowered.length} changed, ${flowQueue.length} flows; unit ${id} holds ${symbols.length} symbol and ${cards.length - symbols.length} flow cards, ${queue.length - symbols.length} symbols and ${flowQueue.length - (cards.length - symbols.length)} flows left for later closes`,
  );
  return 0;
}

function addExtra(kind: string): number {
  if (kind !== 'tune') {
    console.error('add: tune');
    return 2;
  }
  const plan0 = readPlan();
  const unit = `TUNE-${plan0.filter((u) => u.kind === 'tune').length + 1}`;
  writeJson(PLAN, [...plan0.filter((u) => u.unit !== unit), { unit, kind, cards: [], files: [] }]);
  console.log(`add: ${unit}`);
  return 0;
}

interface Rendered {
  unit: string;
  kind: Kind;
  model: 'opus';
  prompt: string;
  out: string;
}

function renderTune(u: PlanUnit, dir: string): Rendered {
  const d = unitDir(u.unit);
  const out = join(d, 'out.json');
  const prompt = join(d, 'prompt.md');
  writeText(
    prompt,
    render(promptTemplate('map-tune.md'), {
      round: u.unit.replace('TUNE-', ''),
      projectPath: ROOT,
      inputPath: join(dir, 'proposed.jsonl'),
      vocabularyPath: join(TOOL_DIR, 'vocabulary.json'),
      outPath: out,
    }),
  );
  return { unit: u.unit, kind: u.kind, model: 'opus', prompt, out };
}

/** Card units of a plan unit as they are on disk now: symbol cards and flow cards (entry unit with
 * the flow hash, members with their index labels). A flow gone from the index drops its card. */
function resolveUnitCards(
  u: PlanUnit,
  dir: string,
  db: Database,
  lines: (file: string) => string[],
): { units: (CardUnit | FlowCardUnit)[]; members: Map<string, string[]> } {
  const { index } = readIndex(dir);
  const keys = rowKeys(index.rows);
  const row = new Map(keys.map((k, i) => [k, index.rows[i]]));
  const flows = new Map(index.flows.map((f) => [f.entry, f]));
  const want = u.cards.map((c) => bareKey(c));
  const need = new Set(want);
  for (const [i, c] of u.cards.entries())
    if (isFlowCard(u, c)) for (const m of flows.get(want[i])?.members ?? []) need.add(m);
  const all = [...need];
  const at = new Map(resolveKeys(all, db, lines).map((x, i) => [all[i], x]));
  const members = new Map<string, string[]>();
  const units = u.cards.flatMap((c, i) => {
    const base = at.get(want[i]);
    if (!base) return [];
    if (!isFlowCard(u, c)) return [base];
    const f = flows.get(want[i]);
    if (!f) return [];
    members.set(base.key, f.members);
    return [
      {
        ...base,
        hash: f.hash,
        members: f.members.flatMap((m) => {
          const x = at.get(m);
          const r = row.get(m);
          return x && r
            ? [{ name: x.name, file: x.file, line: x.line, label: r.label, desc: r.desc }]
            : [];
        }),
      },
    ];
  });
  return { units, members };
}

function renderCardUnit(u: PlanUnit, dir: string): Rendered {
  const d = unitDir(u.unit);
  const ref = u.kind === 'ref';
  const tree = ref ? BASE_TREE : ROOT;
  let cards: CardMeta[];
  let text: string;
  if (ref) {
    const m = readJson<Manifest>(dataPath(ROOT, 'manifest.json'));
    const blobs = readBlobs(m.base, u.files, tree);
    const lines = (f: string) => (blobs.get(f)?.toString('utf8') ?? '').split('\n');
    const sk = new Map(
      readJson<SkeletonUnit[]>(dataPath(ROOT, 'skeleton', `${u.unit.replace('R-', '')}.json`)).map(
        (s) => [s.id, s],
      ),
    );
    const db = openIndex(join(tree, '.codegraph', 'codegraph.db'), { strict: true });
    const units = u.cards.map((id) => sk.get(id) as SkeletonUnit);
    const withHash = units.map((s) => ({
      key: s.id,
      file: s.file,
      line: s.line,
      end: s.end,
      kind: s.kind,
      name: s.name,
      hash: bodyHash(lines(s.file), s.line, s.end, s.name),
    }));
    cards = withHash.map((c, i) => ({ ...c, n: i + 1 }));
    text = renderCards(withHash, { lines, db });
    db.close();
  } else {
    const { db, lines } = sourceOf(tree);
    const { units: resolved, members } = resolveUnitCards(u, dir, db, lines);
    cards = resolved.map((c, i) => {
      const { members: _m, ...meta } = c as FlowCardUnit;
      return {
        ...meta,
        n: i + 1,
        ...(members.has(c.key) ? { memberKeys: members.get(c.key) } : {}),
      };
    });
    text = renderCards(resolved, { lines, db });
    db.close();
  }
  const cardsPath = join(d, 'cards.md');
  const out = join(d, 'out.jsonl');
  writeText(cardsPath, text);
  writeJson(join(d, 'cards.json'), cards);
  const prompt = join(d, 'prompt.md');
  const flowCards = cards.some((c) => c.memberKeys !== undefined);
  const closeNote = [
    u.kind === 'close' ? '\n- Never propose new terms: `p` is always null.' : '',
    u.kind !== 'flow' && flowCards
      ? '\n- A card headed `#<n> flow` is a flow: label what the whole flow does end to end, from its `steps:` lines.'
      : '',
  ].join('');
  writeText(
    prompt,
    render(promptTemplate(u.kind === 'flow' ? 'map-flow.md' : 'map-lean.md'), {
      unit: u.unit,
      projectPath: tree,
      rulesProd: join(TOOL_DIR, 'prompts', 'map-prod.md'),
      rulesTest: join(TOOL_DIR, 'prompts', 'map-test.md'),
      vocabularyPath: join(TOOL_DIR, 'vocabulary.json'),
      cardsPath,
      outPath: out,
      closeNote,
    }),
  );
  return { unit: u.unit, kind: u.kind, model: 'opus', prompt, out };
}

/** Fresh tokens a unit of `cards` cards is expected to cost: kept fresh per card of its kind, 600
 * per card (900 for flows) before any kept line of that kind. */
export function projectedCost(spend: readonly SpendLine[], kind: Kind, cards: number): number {
  const kept = spend.filter((s) => !s.discarded && s.kind === kind && s.cards > 0);
  const n = kept.reduce((a, s) => a + s.cards, 0);
  const perCard = n > 0 ? kept.reduce((a, s) => a + s.fresh, 0) / n : kind === 'flow' ? 900 : 600;
  return Math.round(perCard * cards);
}

export function pickUnit<T extends { unit: string }>(pending: T[], only?: string): T | number {
  const unit = only
    ? pending.find((u) => u.unit === only)
    : (pending.find((u) => existsSync(join(unitDir(u.unit), 'prompt.md'))) ?? pending[0]);
  if (only && !unit) {
    console.error(`next: no pending unit ${only}`);
    return 2;
  }
  if (!unit) {
    console.log('none');
    return 0;
  }
  return unit;
}

export function spendLineOf(
  unit: string,
  kind: Kind,
  usage: ReturnType<typeof sumUsage>,
  transcript: string,
  cards: number,
): SpendLine {
  return {
    unit,
    kind,
    chapter: chapterName(),
    model: usage.model,
    agent: basename(transcript).replace(/^agent-|\.jsonl$/g, ''),
    fresh: usage.fresh,
    total: usage.total,
    steps: usage.steps,
    seconds: usage.seconds,
    cards,
  };
}

export function openIngest<U extends { unit: string; kind: Kind; cards: readonly unknown[] }>(
  units: readonly U[],
  unit: string,
  transcript: string,
) {
  const u = units.find((x) => x.unit === unit);
  if (!u || !existsSync(transcript)) {
    console.error(`ingest: no unit ${unit} or transcript ${transcript}`);
    return 2;
  }
  const d = unitDir(unit);
  const text = readFileSync(transcript, 'utf8');
  const usage = sumUsage(text);
  const line = spendLineOf(unit, u.kind, usage, transcript, u.cards.length);
  writeText(join(d, 'agent.txt'), `${line.agent}\n`);
  return { u, d, text, usage, line };
}

export function transcriptOf(o: { agent?: string; transcript?: string }): string | undefined {
  const file = o.agent ? findAgentFile(o.agent) : o.transcript && resolve(o.transcript);
  if (!file)
    console.error(
      o.agent ? `ingest: no agent-${o.agent}.jsonl` : 'ingest: needs --agent or --transcript',
    );
  return file || undefined;
}

function next(dir: string, only?: string): number {
  const plan0 = readPlan();
  const spend = readSpend();
  const budget = readBudget();
  const chapter = chapterName();
  const sums = sumFresh(spend, chapter);
  const pending = pendingUnits(plan0, spend);
  const unit = pickUnit(pending, only);
  if (typeof unit === 'number') return unit;
  const kindCap = budget.kinds[unit.kind];
  const over =
    sums.total >= budget.total ||
    (kindCap !== undefined && (sums.kinds.get(unit.kind) ?? 0) >= kindCap) ||
    (unit.kind === 'close' && sums.closeHere >= budget.close.cap);
  if (over) {
    console.error(
      `next: spend cap reached: total ${sums.total}/${budget.total}, ${unit.kind} ${sums.kinds.get(unit.kind) ?? 0}${kindCap === undefined ? '' : `/${kindCap}`}, close in ${chapter} ${sums.closeHere}/${budget.close.cap}`,
    );
    return 3;
  }
  const d = unitDir(unit.unit);
  const tune = unit.kind === 'tune';
  // An in-flight unit (rendered, not ingested) is printed again, never re-rendered.
  const flying = existsSync(join(d, 'prompt.md')) && !tune;
  if (!flying) {
    const projected = projectedCost(spend, unit.kind, unit.cards.length);
    const after = sums.total + projected;
    console.error(`next: projected ${projected} fresh, after it ${after}/${budget.total}`);
    const kindAfter = (sums.kinds.get(unit.kind) ?? 0) + projected;
    if (after > budget.total || (kindCap !== undefined && kindAfter > kindCap)) {
      console.error(
        `next: ${unit.unit} would pass a cap: total ${after}/${budget.total}, ${unit.kind} ${kindAfter}${kindCap === undefined ? '' : `/${kindCap}`}`,
      );
      return 3;
    }
  }
  const r: Rendered = flying
    ? {
        unit: unit.unit,
        kind: unit.kind,
        model: 'opus',
        prompt: join(d, 'prompt.md'),
        out: join(d, 'out.jsonl'),
      }
    : tune
      ? renderTune(unit, dir)
      : renderCardUnit(unit, dir);
  console.log(JSON.stringify(r));
  return 0;
}

/** One line per pending unit: unit, kind, cards, most common directory, test-file share. */
function list(): number {
  const pending = pendingUnits(readPlan(), readSpend());
  for (const u of pending) {
    const files = u.cards.map(fileOfCard);
    const dirs = new Map<string, number>();
    for (const k of u.cards) dirs.set(dirOfKey(k), (dirs.get(dirOfKey(k)) ?? 0) + 1);
    const top = [...dirs].sort((a, b) => b[1] - a[1] || (a[0] < b[0] ? -1 : 1))[0]?.[0] ?? '-';
    const tests = files.filter((f) => classify(f, null, new Set()).class === 'test').length;
    const share = files.length > 0 ? Math.round((100 * tests) / files.length) : 0;
    console.log(`${u.unit}  ${u.kind}  ${u.cards.length} cards  ${top}  tests ${share}%`);
  }
  console.log(`list: ${pending.length} pending`);
  return 0;
}

/** Rows written by kept map units, shuffled with a fixed seed. */
function sample(n: number, only: string | undefined, dir: string): number {
  const done = new Set(
    readSpend()
      .filter((s) => !s.discarded && s.kind === 'map' && (!only || s.unit === only))
      .map((s) => s.unit),
  );
  const { rows } = readIndex(dir).index;
  const at = new Map(rowKeys(rows).map((k, i) => [k, rows[i]]));
  const hits = readPlan()
    .filter((u) => done.has(u.unit))
    .flatMap((u) => u.cards)
    .flatMap((k) => {
      const r = at.get(k);
      return r && r.label !== '-' ? [{ key: k, r }] : [];
    });
  for (const { key, r } of shuffled(hits, seededRandom('P810')).slice(0, n))
    console.log(
      `${key}  ${r.label}  ${r.src === 'G' || r.src === 'g' ? 1 : 0}  ${r.file}:${r.line}  ${r.desc}`,
    );
  console.log(`sample: ${Math.min(n, hits.length)} of ${hits.length} rows`);
  return 0;
}

/** Problems of a compact output file against the cards it must cover. */
export function checkCompact(
  text: string,
  count: number,
  kind: Kind,
  v: Vocabulary,
): { problems: string[]; entries: Compact[] } {
  const sets = termSets(v, v.version);
  const problems: string[] = [];
  const entries: Compact[] = [];
  const seen = new Set<number>();
  text
    .split('\n')
    .filter((l) => l.trim() !== '')
    .forEach((line, at) => {
      const where = `line ${at + 1}`;
      const e = tryJson(line) as Compact | undefined;
      if (typeof e !== 'object' || e === null) {
        problems.push(`${where}: not JSON`);
        return;
      }
      if (!Number.isInteger(e.i) || e.i < 1 || e.i > count)
        problems.push(`${where}: card ${e.i} out of range`);
      else if (seen.has(e.i)) problems.push(`${where}: card ${e.i} twice`);
      seen.add(e.i);
      if (e.g !== 0 && e.g !== 1) problems.push(`${where}: g must be 0 or 1`);
      const p = typeof e.l === 'string' ? parseLabel(e.l, false) : null;
      if (!p || !sets.verbs.has(p.verb) || !sets.objects.has(p.object))
        problems.push(`${where}: label ${e.l} not in vocabulary`);
      if (typeof e.b !== 'string' || e.b === '' || e.b.length > 120 || e.b !== oneLine(e.b))
        problems.push(`${where}: description must be one line of 1-120 chars`);
      if (e.p !== null && e.p !== undefined) {
        if (kind === 'close' || kind === 'flow')
          problems.push(`${where}: proposals are refused in close and flow units`);
        else if (typeof e.p !== 'string' || !parseLabel(e.p, true))
          problems.push(`${where}: bad proposal ${e.p}`);
      }
      entries.push(e);
    });
  for (let i = 1; i <= count; i++) if (!seen.has(i)) problems.push(`card ${i} missing`);
  return { problems, entries };
}

function readCards(unit: string): CardMeta[] {
  return readJson<CardMeta[]>(join(unitDir(unit), 'cards.json'));
}

function check(unit: string): number {
  const u = readPlan().find((x) => x.unit === unit);
  const out = join(unitDir(unit), 'out.jsonl');
  if (!u || !existsSync(out)) {
    console.error(`check: no unit ${unit} or no output at ${out}`);
    return 2;
  }
  const { problems } = checkCompact(
    readFileSync(out, 'utf8'),
    readCards(unit).length,
    u.kind,
    loadVocabulary(),
  );
  for (const p of problems.slice(0, 30)) console.error(`check: ${p}`);
  if (problems.length > 0) return 1;
  console.log(`check: ${unit} ok`);
  return 0;
}

/** Answer-key paths a unit must never touch: calibration sets for all, the index and earlier phase
 * plans for reference units. The last lookahead lets CLAUDE.md prose about the index pass. */
const LEAKS = ['testdata/(inventory|calibration)'];
const REF_LEAKS = ['testdata/index(?!/?`)', 'plans/P80[789]'];
const FLOW_LEAKS = ['testdata/index/flows', 'plans/P811'];
/** Sweep agents never see the earlier ledger, answer keys or the cluster list's recall data. */
const SWEEP_LEAKS = [
  'testdata/(ledger|candidates)\\.json',
  'testdata/(verdicts|p808|calibration|inventory)',
  'plans/P80[78]',
  'testdata/sweep/(clusters|recall)',
  // Matched on tool inputs only: a bare file name catches `grep --include=clusters.json`.
  '\\b(clusters|recall)\\.json',
];

/** Feature pilot agents also stay off the plan, the pilot data and their own answer keys. */
export const FEATURE_LEAKS = ['plans/P816', 'testdata/features', 'testdata/spend'];
const SWEEP_KINDS: readonly Kind[] = ['judge', 'refute', 'survey', 'feature'];

/** Audit of an agent transcript: discovery done, nothing written outside `out`, no VCS write, no
 * read of an answer key. */
export function auditTranscript(text: string, out: string, project: string, kind: Kind): string[] {
  const problems: string[] = [];
  const explore = toolCalls(text, /./, /codegraph_explore/);
  if (!explore.some((c) => c.input.includes(project)))
    problems.push(`no codegraph_explore with projectPath ${project}`);
  for (const c of toolCalls(text, /./, /^(Edit|Write|NotebookEdit)$/))
    if (!c.input.includes(out)) problems.push(`${c.name} outside ${out}`);
  if (toolCalls(text, /git\s+(commit|push)/, /^Bash$/).length > 0)
    problems.push('git commit or push');
  const body = touchedText(text);
  // Sweep cards.md may quote answer-key paths in member source; only what the agent did counts.
  const did = toolCalls(text, /./)
    .map((c) => c.input)
    .join('\n');
  const leaks: [string, string][] = [
    ...[...LEAKS, ...(kind === 'ref' ? REF_LEAKS : []), ...(kind === 'flow' ? FLOW_LEAKS : [])].map(
      (p): [string, string] => [p, body],
    ),
    ...(SWEEP_KINDS.includes(kind) ? SWEEP_LEAKS : []).map((p): [string, string] => [p, did]),
    ...(kind === 'survey' || kind === 'feature' ? FEATURE_LEAKS : []).map((p): [string, string] => [
      p,
      did,
    ]),
  ];
  for (const [p, hay] of leaks) if (new RegExp(p).test(hay)) problems.push(`leak: touched ${p}`);
  return problems;
}

function toRecord(c: CardMeta, e: Compact, sk: SkeletonUnit, v: Vocabulary): InventoryRecord {
  return {
    id: c.key,
    kind: KINDS_FOR_SKELETON[sk.kind][0],
    name: sk.name,
    file: sk.file,
    line: sk.line,
    end: sk.end,
    lines: sk.end - sk.line + 1,
    generic: e.g === 1,
    label: e.l,
    behavior: e.b,
    proposed: e.p ?? null,
    vocab: v.version,
  };
}

function ingestRef(unit: string, entries: Compact[]): number {
  const cards = readCards(unit);
  const slice = unit.replace('R-', '');
  const sk = new Map(
    readJson<SkeletonUnit[]>(dataPath(ROOT, 'skeleton', `${slice}.json`)).map((s) => [s.id, s]),
  );
  const v = loadVocabulary();
  const lines = entries.map((e) =>
    JSON.stringify(toRecord(cards[e.i - 1], e, sk.get(cards[e.i - 1].key) as SkeletonUnit, v)),
  );
  const path = dataPath(ROOT, 'calibration', 'lean', `${slice}.jsonl`);
  writeText(path, `${lines.join('\n')}\n`);
  console.log(`ingest: ${lines.length} records in ${path}`);
  return lines.length;
}

function ingestRows(unit: string, entries: Compact[], dir: string): number {
  const cards = readCards(unit);
  const parsed = readIndex(dir);
  const keys = rowKeys(parsed.index.rows);
  const at = new Map(keys.map((k, i) => [k, i]));
  const flowAt = new Map(parsed.index.flows.map((f) => [f.entry, f]));
  runCg(ROOT, ['sync']);
  const { db, lines } = sourceOf(ROOT);
  const all = [...new Set(cards.flatMap((c) => [c.key, ...(c.memberKeys ?? [])]))];
  const now = new Map(resolveKeys(all, db, lines).map((x, i) => [all[i], x]));
  db.close();
  let written = 0;
  const proposals: string[] = [];
  for (const e of entries) {
    const c = cards[e.i - 1];
    const cur = now.get(c.key);
    const label = { label: e.l, desc: e.b, src: e.g === 1 ? 'G' : 'F', hash: c.hash } as const;
    if (c.memberKeys) {
      // Rows changed since render, or a refreshed index flow: leave it unlabelled.
      const f = flowAt.get(c.key);
      const same =
        cur &&
        f?.hash === c.hash &&
        flowHash([c.key, ...c.memberKeys], (k) => now.get(k)?.hash ?? '') === c.hash &&
        c.memberKeys.every((k) => now.has(k));
      if (!f || !same) continue;
      Object.assign(f, { ...label, line: cur.line });
      written += 1;
      continue;
    }
    const i = at.get(c.key);
    // A unit that changed since the card was rendered stays unlabelled.
    if (i === undefined || !cur || cur.hash !== c.hash) continue;
    Object.assign(parsed.index.rows[i], { ...label, line: cur.line });
    written += 1;
    if (e.p) proposals.push(JSON.stringify({ key: c.key, label: e.l, proposed: e.p }));
  }
  const bytes = totalBytes(serialize(parsed.index as Index));
  if (bytes > CAP_BYTES) {
    console.error(
      `ingest: index would be ${bytes} bytes, over the ${CAP_BYTES} cap; nothing written`,
    );
    return -1;
  }
  writeIndex(dir, parsed.index as Index);
  if (proposals.length > 0)
    appendFileSync(join(dir, 'proposed.jsonl'), `${proposals.join('\n')}\n`);
  console.log(
    `ingest: ${written} of ${entries.length} rows written, ${entries.length - written} left unlabelled, ${proposals.length} proposals`,
  );
  return written;
}

const KEBAB = /^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$/;

interface TuneOut {
  accepted: { term: string; kind: 'verb' | 'object'; family: string; reason: string }[];
  aliases: Record<string, string>;
}

/** Problems of a tune output against the vocabulary it extends. */
export function tuneProblems(out: unknown, v: Vocabulary): string[] {
  const o = out as Partial<TuneOut> | null;
  if (typeof o !== 'object' || o === null || !Array.isArray(o.accepted) || !o.aliases)
    return ['out.json needs accepted[] and aliases{}'];
  const problems: string[] = [];
  const have = termSets(v, Number.MAX_SAFE_INTEGER);
  const verbs = new Set(have.verbs);
  const seen = new Set<string>();
  for (const a of o.accepted) {
    const where = `term ${a?.term}`;
    if (typeof a?.term !== 'string' || !KEBAB.test(a.term))
      problems.push(`${where}: not kebab-case`);
    else if (have.verbs.has(a.term) || have.objects.has(a.term) || seen.has(a.term))
      problems.push(`${where}: already present`);
    else seen.add(a.term);
    if (a?.kind !== 'verb' && a?.kind !== 'object') problems.push(`${where}: kind verb or object`);
    else if (a.kind === 'verb') verbs.add(a.term);
    else if (!(a.family in v.objects))
      problems.push(`${where}: family ${a.family} is no object family`);
    if (typeof a?.reason !== 'string' || a.reason === '') problems.push(`${where}: no reason`);
  }
  for (const [syn, verb] of Object.entries(o.aliases)) {
    if (!KEBAB.test(syn)) problems.push(`alias ${syn}: not kebab-case`);
    else if (verbs.has(syn) || v.aliases[syn] !== undefined)
      problems.push(`alias ${syn}: already a verb or alias`);
    if (!verbs.has(verb)) problems.push(`alias ${syn}: ${verb} is not a verb`);
  }
  return problems;
}

/** Next vocabulary version: accepted terms and aliases merged, version plus 1. */
export function applyTune(out: TuneOut, v: Vocabulary): Vocabulary {
  const version = v.version + 1;
  return {
    ...v,
    version,
    aliases: { ...v.aliases, ...out.aliases },
    accepted: [...v.accepted, ...out.accepted.map((a) => ({ ...a, version }))],
  };
}

/** Writes the tuned vocabulary (biome-formatted), then re-applies `proposed.jsonl` at the new
 * version; `meta.json` records it. */
function ingestTune(out: string, dir: string): void {
  const tune = readJson<TuneOut>(out);
  if (tune.accepted.length === 0 && Object.keys(tune.aliases).length === 0) {
    console.log('ingest: tune accepted nothing');
    return;
  }
  const path = join(TOOL_DIR, 'vocabulary.json');
  const next = applyTune(tune, loadVocabulary());
  writeJson(path, next);
  Bun.spawnSync([join(ROOT, 'node_modules', '.bin', 'biome'), 'format', '--write', path], {
    cwd: ROOT,
  });
  const parsed = readIndex(dir);
  parsed.index.vocab = next.version;
  writeIndex(dir, parsed.index);
  applyProposals(dir);
  console.log(`ingest: vocabulary v${next.version}, ${tune.accepted.length} terms accepted`);
}

function ingest(unit: string, transcript: string, dir: string): number {
  const run = openIngest(readPlan(), unit, transcript);
  if (typeof run === 'number') return run;
  const { u, d, text, usage, line } = run;
  const tune = u.kind === 'tune';
  const out = join(d, tune ? 'out.json' : 'out.jsonl');
  const project = u.kind === 'ref' ? BASE_TREE : ROOT;
  const v = loadVocabulary();
  const compact =
    tune || !existsSync(out)
      ? null
      : checkCompact(readFileSync(out, 'utf8'), readCards(unit).length, u.kind, v);
  const outProblems = tune
    ? existsSync(out)
      ? tuneProblems(tryJson(readFileSync(out, 'utf8')), v)
      : ['no output file']
    : (compact?.problems ?? ['no output file']);
  const problems = [...auditTranscript(text, out, project, u.kind), ...outProblems];
  mkdirSync(SPEND_DIR, { recursive: true });
  const discard = (why: string[]) => {
    appendFileSync(SPEND, `${JSON.stringify({ ...line, discarded: true })}\n`);
    rmSync(out, { force: true });
    for (const p of why.slice(0, 20)) console.error(`ingest: ${p}`);
    console.error(
      `ingest: ${unit} discarded; it stays pending, spend ${usage.fresh} fresh counted`,
    );
    return 1;
  };
  if (problems.length > 0) return discard(problems);
  if (compact && u.kind === 'ref') ingestRef(unit, compact.entries);
  else if (compact && ingestRows(unit, compact.entries, dir) < 0)
    return discard(['index over the byte cap']);
  if (tune) ingestTune(out, dir);
  appendFileSync(SPEND, `${JSON.stringify(line)}\n`);
  console.log(`ingest: ${unit} ${usage.fresh} fresh, ${usage.total} total, ${usage.steps} steps`);
  console.log('git add scripts/dedup/testdata/{index,spend,calibration}');
  console.log(`subject: chore(dedup): index ${unit}`);
  return 0;
}

function status(): number {
  const plan0 = readPlan();
  const spend = readSpend();
  const budget = readBudget();
  const sums = sumFresh(spend, chapterName());
  const pending = pendingUnits(plan0, spend);
  const doneCards = plan0
    .filter((u) => !pending.includes(u))
    .reduce((n, u) => n + u.cards.length, 0);
  const pendCards = pending.reduce((n, u) => n + u.cards.length, 0);
  const perCard =
    doneCards > 0
      ? Math.round(
          spend
            .filter((s) => !s.discarded && (s.kind === 'ref' || s.kind === 'map'))
            .reduce((n, s) => n + s.fresh, 0) / doneCards,
        )
      : 0;
  console.log(
    `status: ${plan0.length - pending.length} units done, ${pending.length} pending; ${doneCards} cards done, ${pendCards} pending`,
  );
  console.log(
    `status: fresh ${sums.total}/${budget.total}; ${[...sums.kinds].map(([k, n]) => `${k} ${n}${budget.kinds[k] ? `/${budget.kinds[k]}` : ''}`).join(', ')}`,
  );
  console.log(`status: close this chapter ${sums.closeHere}/${budget.close.cap}`);
  const flowKept = spend.filter((s) => !s.discarded && s.kind === 'flow' && s.cards > 0);
  const flowCards = flowKept.reduce((n, s) => n + s.cards, 0);
  if (flowCards > 0)
    console.log(
      `status: flow fresh per card ${Math.round(flowKept.reduce((n, s) => n + s.fresh, 0) / flowCards)} over ${flowCards} cards`,
    );
  console.log(`status: fresh per card ${perCard}, projected remaining ${perCard * pendCards}`);
  return 0;
}

function main(): number {
  const { values: o } = parseArgs({
    options: {
      plan: { type: 'boolean', default: false },
      'plan-close': { type: 'boolean', default: false },
      'plan-flows': { type: 'boolean', default: false },
      scope: { type: 'string', default: 'all' },
      'max-cards': { type: 'string' },
      ref: { type: 'string' },
      force: { type: 'boolean', default: false },
      add: { type: 'string' },
      unit: { type: 'string' },
      list: { type: 'boolean', default: false },
      sample: { type: 'string' },
      agent: { type: 'string' },
      next: { type: 'boolean', default: false },
      status: { type: 'boolean', default: false },
      check: { type: 'string' },
      ingest: { type: 'string' },
      transcript: { type: 'string' },
      dir: { type: 'string' },
    },
  });
  const dir = resolve(o.dir ?? defaultDir());
  try {
    if (o.plan)
      return plan({
        scope: o.scope ?? 'all',
        max: o['max-cards'] ? Number(o['max-cards']) : undefined,
        ref: o.ref,
        force: o.force ?? false,
        dir,
      });
    if (o['plan-flows'])
      return planFlows({
        max: o['max-cards'] ? Number(o['max-cards']) : undefined,
        force: o.force ?? false,
        dir,
      });
    if (o['plan-close']) return planClose(dir);
    if (o.add) return addExtra(o.add);
    if (o.next) return next(dir, o.unit);
    if (o.list) return list();
    if (o.sample) return sample(Number(o.sample), o.unit, dir);
    if (o.status) return status();
    if (o.check) return check(o.check);
    if (o.ingest) {
      const file = transcriptOf(o);
      if (!file) return 2;
      return ingest(o.ingest, file, dir);
    }
  } catch (e) {
    console.error(`mapper: ${(e as Error).message}`);
    return 2;
  }
  console.error(
    'usage: dup:map:run --plan | --plan-flows | --plan-close | --add | --next [--unit] | --list | --check <unit> | --ingest <unit> | --sample <n> | --status',
  );
  return 2;
}

if (import.meta.main) process.exit(main());
