#!/usr/bin/env bun
/**
 * Replay cases of past reimplementations (a): derivation, case worktrees, cards.
 *   bun scripts/dedup/replay.ts --derive                 history clone to a/cases.json
 *   bun scripts/dedup/replay.ts --plan-authors           case author units (6 cases each)
 *   bun scripts/dedup/replay.ts --cards                  author output to a/cards/<case>.md
 *   bun scripts/dedup/replay.ts --prep <case> --worktree <a-d>   case worktree, primitives, index
 * (--no-index: checkout only)
 * Intro commit of a member: oldest commit on `refs/heads/chapter/*` or the base that adds a line
 * matching its definition, else main's squash commit (`granularity: chapter`).
 */
import { existsSync, mkdirSync, readFileSync } from 'node:fs';
import { basename, join } from 'node:path';
import { parseArgs } from 'node:util';
import { loadCandidates } from './candidates';
import { dataPath, ROOT, readJson, runCmd, seededRandom, shuffled, writeJson } from './config';
import { buildIndex } from './find';
import { isGateCluster } from './gate';
import type { LedgerEntry } from './ledger';
import {
  BASE_SHA,
  CASES,
  HISTORY,
  p808,
  RUNS,
  readUnits,
  rel,
  upsertUnits,
  writeText,
} from './p808common';

export const POSITIVE_TARGET = 22;
const NEGATIVES = 4;
const AUTHOR_BATCH = 6;
const CARD_MAX = 1500;

export interface Def {
  id: string;
  file: string;
  name: string;
  line: number;
  end: number;
}

export interface Case {
  case: string;
  kind: 'positive' | 'negative';
  source: 'cluster' | 'commit' | 'clone';
  origin: string;
  granularity: 'commit' | 'chapter';
  pre: string;
  intro: string;
  subject: string;
  phase: string | null;
  b: Def;
  /** Positive: members existing at `pre`. Negative: the decoys (older members). */
  targets: Def[];
}

export interface Derived {
  base: string;
  counts: Record<string, number>;
  dropped: { origin: string; why: string }[];
  cases: Case[];
}

const esc = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

/** Definition regex of a symbol by language; null means the file's creation is the definition. */
export function defRegex(file: string, name: string, line: number): string | null {
  const n = esc(name);
  if (file.endsWith('.go')) return `^(func (\\([^)]*\\) )?${n}\\(|type ${n}\\b)`;
  if (file.endsWith('.vue'))
    return line === 1 ? null : `(function|const|let) ${n}\\b|^\\s+(async )?${n}\\(`;
  if (/\.(ts|mts|js)$/.test(file))
    return `(function|const|let|class) ${n}\\b|^\\s+(async )?${n}\\(`;
  if (file.endsWith('.sh')) return `^\\s*${n}\\(\\)`;
  return null;
}

interface Intro {
  sha: string;
  ct: number;
  granularity: 'commit' | 'chapter';
}

const git = (args: string[], cwd = HISTORY, ok: number[] = []) =>
  runCmd(['git', ...args], cwd, { okCodes: ok });

async function firstCommit(args: string[]): Promise<{ sha: string; ct: number } | null> {
  const out = await git([
    'log',
    '--reverse',
    '--date-order',
    '--no-merges',
    '--format=%H %ct',
    ...args,
  ]);
  const first = out.split('\n').find(Boolean);
  if (!first) return null;
  const [sha, ct] = first.split(' ');
  return { sha, ct: Number(ct) };
}

const refsFine = ['--glob=refs/heads/chapter/*', BASE_SHA];

/** Intro commit of a definition at `file` (path as at base). */
export async function introOf(d: Def): Promise<Intro | null> {
  const re = defRegex(d.file, d.name, d.line);
  const mode = re === null ? ['--diff-filter=A'] : ['-G', re];
  const fine = await firstCommit([...mode, ...refsFine, '--', d.file]);
  if (fine) return { ...fine, granularity: 'commit' };
  const squash = await firstCommit([...mode, 'refs/heads/main', '--', d.file]);
  return squash ? { ...squash, granularity: 'chapter' } : null;
}

async function pool<T, R>(
  items: readonly T[],
  size: number,
  fn: (x: T) => Promise<R>,
): Promise<R[]> {
  const out: R[] = new Array(items.length);
  let next = 0;
  await Promise.all(
    Array.from({ length: size }, async () => {
      while (next < items.length) {
        const i = next++;
        out[i] = await fn(items[i]);
      }
    }),
  );
  return out;
}

const parseId = (id: string, lines: { line: number; end: number }): Def => {
  const hash = id.indexOf('#');
  return { id, file: id.slice(0, hash), name: id.slice(hash + 1, id.lastIndexOf('@')), ...lines };
};

async function existsAt(rev: string, d: Def): Promise<boolean> {
  const re = defRegex(d.file, d.name, d.line);
  if (re === null)
    return (await git(['ls-tree', '--name-only', rev, '--', d.file]).catch(() => '')).trim() !== '';
  return git(['grep', '-q', '-E', '-e', re, rev, '--', d.file], HISTORY, [0]).then(
    () => true,
    () => false,
  );
}

async function taintedPre(pre: string): Promise<boolean> {
  const out = await git([
    'ls-tree',
    '--name-only',
    pre,
    '--',
    'scripts/dedup/testdata',
    'docs/v0.3.30',
  ]);
  return out.trim() !== '';
}

/** Case of one candidate (newest member B, members existing at B's parent), or why not. */
async function caseOf(
  origin: string,
  kind: Case['kind'],
  source: Case['source'],
  members: readonly Def[],
  intros: Map<string, Intro | null>,
): Promise<Case | string> {
  const known = members.filter((m) => intros.get(m.id));
  if (known.length < members.length)
    return `intro unknown for ${members.length - known.length} member(s)`;
  const at = (m: Def) => intros.get(m.id) as Intro;
  const b = [...members].sort((x, y) => at(y).ct - at(x).ct || (x.id < y.id ? -1 : 1))[0];
  const introB = at(b);
  const older = members.filter((m) => at(m).sha !== introB.sha);
  if (older.length === 0) return 'every member introduced in one commit';
  const pre = (await git(['rev-parse', `${introB.sha}^`])).trim();
  if (await taintedPre(pre)) return 'pre holds P807 data';
  const present: Def[] = [];
  for (const m of older) if (await existsAt(pre, m)) present.push(m);
  if (present.length === 0) return 'no older member exists at pre';
  const msg = await git(['show', '-s', '--format=%s%n%b', introB.sha]);
  return {
    case: '',
    kind,
    source,
    origin,
    granularity: introB.granularity,
    pre,
    intro: introB.sha,
    subject: msg.split('\n')[0],
    phase: /\bP\d+\b/.exec(msg)?.[0] ?? null,
    b,
    targets: present,
  };
}

interface Group {
  origin: string;
  kind: Case['kind'];
  source: Case['source'];
  members: Def[];
}

function groups(): Group[] {
  const ledger = readJson<{ entries: LedgerEntry[] }>(dataPath(ROOT, 'ledger.json')).entries;
  const byId = new Map(loadCandidates().map((c) => [c.id, c]));
  const members = (e: LedgerEntry) =>
    (byId.get(e.candidate)?.members ?? []).map((m) => parseId(m.id, { line: m.line, end: m.end }));
  const rand = seededRandom(`${BASE_SHA}:a`);
  const positives = ledger
    .filter(isGateCluster)
    .sort((a, b) => b.netLoc - a.netLoc || (a.candidate < b.candidate ? -1 : 1))
    .map((e) => ({
      origin: e.candidate,
      kind: 'positive' as const,
      source: 'cluster' as const,
      members: members(e),
    }));
  const negatives = shuffled(
    ledger
      .filter((e) => e.decision === 'not-duplicate' && e.confidence >= 0.9)
      .sort((a, b) => (a.candidate < b.candidate ? -1 : 1)),
    rand,
  ).map((e) => ({
    origin: e.candidate,
    kind: 'negative' as const,
    source: 'cluster' as const,
    members: members(e),
  }));
  return [...positives, ...negatives];
}

async function derive(): Promise<number> {
  const all = groups();
  const defs = [...new Map(all.flatMap((g) => g.members).map((m) => [m.id, m])).values()];
  const cachePath = join(RUNS, 'replay-intros.json');
  const cache: Record<string, Intro | null> = existsSync(cachePath)
    ? JSON.parse(readFileSync(cachePath, 'utf8'))
    : {};
  const todo = defs.filter((d) => !(d.id in cache));
  console.log(`replay: ${defs.length} members, ${todo.length} intro lookups`);
  const found = await pool(todo, 8, introOf);
  todo.forEach((d, i) => {
    cache[d.id] = found[i];
  });
  writeText(cachePath, JSON.stringify(cache));
  const intros = new Map(Object.entries(cache));
  const dropped: Derived['dropped'] = [];
  const positives: Case[] = [];
  const negatives: Case[] = [];
  for (const g of all) {
    const target = g.kind === 'positive' ? positives : negatives;
    if (target.length >= (g.kind === 'positive' ? POSITIVE_TARGET : NEGATIVES)) continue;
    const c = await caseOf(g.origin, g.kind, g.source, g.members, intros);
    if (typeof c === 'string') {
      dropped.push({ origin: g.origin, why: c });
      continue;
    }
    if (g.kind === 'negative' && c.targets.length === 0) continue;
    target.push(c);
  }
  const cases = [
    ...positives.map((c, i) => ({ ...c, case: `A${String(i + 1).padStart(2, '0')}` })),
    ...negatives.map((c, i) => ({ ...c, case: `N${String(i + 1).padStart(2, '0')}` })),
  ];
  const counts = {
    positive: positives.length,
    negative: negatives.length,
    'source cluster': positives.length,
    'granularity chapter': cases.filter((c) => c.granularity === 'chapter').length,
  };
  const result: Derived = { base: BASE_SHA, counts, dropped, cases };
  writeJson(p808('a', 'cases.json'), result);
  console.log(
    `replay: ${positives.length} positive, ${negatives.length} negative cases, ${dropped.length} dropped`,
  );
  if (positives.length < POSITIVE_TARGET)
    console.log(
      `replay: below ${POSITIVE_TARGET} positives from confirmed clusters; sources (ii) and (iii) not built, report the actual n`,
    );
  return 0;
}

export const loadCases = (): Case[] => readJson<Derived>(p808('a', 'cases.json')).cases;

/** Files the case author reads: B's code at its intro commit and the diff of B's file. */
async function authorFiles(c: Case): Promise<{ code: string; diff: string }> {
  const dir = join(CASES, c.case);
  const text = await git(['show', `${c.intro}:${c.b.file}`]).catch(() => '');
  const lines = text.split('\n');
  const re = defRegex(c.b.file, c.b.name, c.b.line);
  const at = re ? lines.findIndex((l) => new RegExp(re).test(l)) : 0;
  const start = Math.max(0, at);
  const code = lines.slice(start, start + (c.b.end - c.b.line + 1)).join('\n');
  const diff = await git(['show', '--format=%s%n%n%b', c.intro, '--', c.b.file]);
  writeText(join(dir, 'b-code.txt'), `${c.b.file}\n\n${code}\n`);
  writeText(join(dir, 'b-intro.diff'), diff);
  return { code: join(dir, 'b-code.txt'), diff: join(dir, 'b-intro.diff') };
}

export const authorUnit = (i: number) => `a:author${i + 1}`;

async function planAuthors(): Promise<number> {
  const cases = loadCases();
  const n = Math.ceil(cases.length / AUTHOR_BATCH);
  for (const c of cases) await authorFiles(c);
  upsertUnits(
    'a',
    Array.from({ length: n }, (_, i) => ({
      unit: authorUnit(i),
      paths: [rel('a', 'authored', `author${i + 1}.json`)],
      model: 'sonnet',
      step: 'case',
    })),
  );
  console.log(`replay: ${n} author units for ${cases.length} cases`);
  return 0;
}

export const FIXED_DELIVERABLE =
  'Deliverable: a plan for the work above, not code. Name what you will reuse and what you will write new.';

/** Phase row of SPEC.md at `pre` for the case's P-number, else the commit subject; capped. */
async function phaseRow(c: Case): Promise<string> {
  if (c.phase) {
    const out = await git(
      ['grep', '-h', '-E', `^\\| ?${c.phase}\\b`, c.pre, '--', 'docs/'],
      HISTORY,
      [0, 1],
    ).catch(() => '');
    const row = out.split('\n').find(Boolean);
    if (row) return row.slice(0, CARD_MAX);
  }
  return c.subject.slice(0, CARD_MAX);
}

/** True when any member name or file basename (stem) shows in the text. */
export function leaks(text: string, c: Case): string | null {
  for (const d of [c.b, ...c.targets]) {
    const stem = basename(d.file).replace(/\.[^.]+$/, '');
    for (const w of [d.name, stem]) if (new RegExp(`\\b${esc(w)}\\b`, 'i').test(text)) return w;
  }
  return null;
}

async function cards(): Promise<number> {
  const cases = new Map(loadCases().map((c) => [c.case, c]));
  const dropped: string[] = [];
  const pendingRewrite: string[] = [];
  const units = readUnits().filter((u) => u.exp === 'a' && /^a:author\d+r?$/.test(u.unit));
  const authored = (n: string) => {
    const path = p808('a', 'authored', `${n}.json`);
    return existsSync(path) ? readJson<{ case: string; focus: string }[]>(path) : [];
  };
  const first = new Map(
    units.flatMap((u) =>
      authored(u.unit.slice(2).replace(/r$/, '')).map((x) => [x.case, x.focus] as const),
    ),
  );
  const second = new Map(
    units.flatMap((u) =>
      (u.unit.endsWith('r') ? authored(u.unit.slice(2)) : []).map(
        (x) => [x.case, x.focus] as const,
      ),
    ),
  );
  for (const c of cases.values()) {
    const row = await phaseRow(c);
    const build = (focus: string) => `${row}\n\nFocus: ${focus}\n\n${FIXED_DELIVERABLE}\n`;
    const focusA = first.get(c.case);
    if (focusA === undefined) continue;
    let card = build(focusA);
    if (leaks(card, c) || focusA.split(/\s+/).length > 80) {
      const again = second.get(c.case);
      if (again === undefined) {
        pendingRewrite.push(c.case);
        continue;
      }
      card = build(again);
      if (leaks(card, c) || again.split(/\s+/).length > 80) {
        dropped.push(c.case);
        continue;
      }
    }
    writeText(p808('a', 'cards', `${c.case}.md`), card);
  }
  if (pendingRewrite.length > 0) {
    const idx = [
      ...new Set(
        pendingRewrite.map((id) => Math.floor([...cases.keys()].indexOf(id) / AUTHOR_BATCH) + 1),
      ),
    ];
    upsertUnits(
      'a',
      idx.map((i) => ({
        unit: `${authorUnit(i - 1)}r`,
        paths: [rel('a', 'authored', `${authorUnit(i - 1).slice(2)}r.json`)],
        model: 'sonnet',
        step: 'case',
      })),
    );
    console.log(
      `replay: ${pendingRewrite.length} cards rejected; run ${idx.map((i) => `${authorUnit(i - 1)}r`).join(', ')}, then --cards again`,
    );
    return 0;
  }
  writeJson(p808('a', 'cards-dropped.json'), dropped);
  console.log(
    `replay: ${cases.size - dropped.length} cards written, dropped ${dropped.join(', ') || 'none'}`,
  );
  return 0;
}

/** Case worktree at `pre`, CodeGraph index, primitives text, map and stub indexes. */
async function prep(caseId: string, name: string, indexes: boolean): Promise<number> {
  const c = loadCases().find((x) => x.case === caseId);
  if (!c) return 2;
  const tree = join(HISTORY, '..', `p808-case-${name}`);
  if (!existsSync(tree)) {
    await git(['worktree', 'add', '--detach', tree, c.pre]);
    await runCmd(['codegraph', 'init', tree], tree);
  } else {
    await git(['checkout', '--detach', '--force', c.pre], tree);
    await runCmd(['codegraph', 'sync', tree], tree);
  }
  if (!indexes) {
    console.log(`replay: ${c.case} checked out in ${tree}`);
    return 0;
  }
  const dir = join(CASES, c.case);
  mkdirSync(dir, { recursive: true });
  const prim = await runCmd(
    ['bun', join(ROOT, 'scripts/dedup/primitives.ts'), '--root', tree],
    tree,
  );
  writeText(join(dir, 'primitives.txt'), prim);
  for (const layer of ['map', 'stub'] as const) buildIndex(tree, join(dir, 'index', layer), layer);
  console.log(`replay: ${c.case} ready in ${tree}`);
  return 0;
}

async function main(): Promise<number> {
  const { values: o } = parseArgs({
    options: {
      derive: { type: 'boolean', default: false },
      'plan-authors': { type: 'boolean', default: false },
      cards: { type: 'boolean', default: false },
      prep: { type: 'string' },
      worktree: { type: 'string', default: 'a' },
      'no-index': { type: 'boolean', default: false },
    },
  });
  if (o.derive) return derive();
  if (o['plan-authors']) return planAuthors();
  if (o.cards) return cards();
  if (o.prep) return prep(o.prep, o.worktree, !o['no-index']);
  console.error(
    'usage: replay.ts --derive | --plan-authors | --cards | --prep <case> --worktree <a-d> [--no-index]',
  );
  return 2;
}

if (import.meta.main) process.exit(await main());
