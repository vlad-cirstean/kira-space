#!/usr/bin/env bun
/**
 * Map-building runner: Opus agents label index rows, one unit in flight, resumable from disk and
 * git. Orchestrator loop: `--next`, spawn the agent on the printed prompt, `--check`, `--ingest`,
 * commit the printed line. See docs/DEV_ENVIRONMENT.md "Capability index".
 *   bun run dup:map:run --plan [--scope all|prefiltered] [--max-cards N] [--ref S013,T010]
 *     [--force]
 *   bun run dup:map:run --plan-close
 *   bun run dup:map:run --add tune|cluster [--family <f>]
 *   bun run dup:map:run --next | --status
 *   bun run dup:map:run --check <unit>
 *   bun run dup:map:run --ingest <unit> --transcript <agent jsonl>
 * `--dir <index dir>` points every step at another index (scratch runs).
 */
import { appendFileSync, existsSync, mkdirSync, readFileSync, rmSync } from 'node:fs';
import { basename, join, resolve } from 'node:path';
import { parseArgs } from 'node:util';
import {
  defaultDir,
  type Index,
  oneLine,
  readIndex,
  readLines,
  rowKeys,
  writeIndex,
} from './capindex';
import { type CardUnit, renderCards, resolveKeys } from './cards';
import {
  CLOSE_QUEUE,
  DOMAIN_NOUNS,
  dataPath,
  git,
  ROOT,
  readBlobs,
  readJson,
  TOOL_DIR,
  tryJson,
  writeJson,
} from './config';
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
import { sumUsage, toolCalls } from './usage';
import { splitWords } from './words';

export type Kind = 'ref' | 'map' | 'tune' | 'cluster' | 'close';

export interface PlanUnit {
  unit: string;
  kind: Kind;
  /** Index row keys (`file#symbol~n`), or skeleton ids for `ref`. */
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

interface Budget {
  total: number;
  kinds: Record<string, number>;
  close: { cap: number; batch: number };
}

interface CardMeta extends CardUnit {
  n: number;
}

export interface Compact {
  i: number;
  g: 0 | 1;
  l: string;
  b: string;
  p: string | null;
}

const CARDS_PER_UNIT = 380;
/** `DEDUP_SPEND` redirects plan, spend log and budget (scratch runs). */
const SPEND_DIR = process.env.DEDUP_SPEND ?? dataPath(ROOT, 'spend');
const PLAN = join(SPEND_DIR, 'units.json');
const SPEND = join(SPEND_DIR, 'index.jsonl');
const BUDGET = join(SPEND_DIR, 'budget.json');
const RUNS = process.env.DEDUP_RUNS ?? join(WORKTREES, 'index-runs');
const BASE_TREE = join(WORKTREES, 'base');
const TRAILERS =
  'Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\\nClaude-Session: https://claude.ai/code/session_01SXaFcuzhJ7pNLoUugEooMH';

const unitDir = (unit: string) => join(RUNS, unit);
const chapterName = () => git(['branch', '--show-current']).trim() || 'detached';

const readPlan = (): PlanUnit[] => (existsSync(PLAN) ? readJson<PlanUnit[]>(PLAN) : []);
const readBudget = (): Budget => readJson<Budget>(BUDGET);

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

/** First unit without a kept spend line. */
export function pendingUnits(plan: readonly PlanUnit[], spend: readonly SpendLine[]): PlanUnit[] {
  const done = new Set(spend.filter((s) => !s.discarded).map((s) => s.unit));
  return plan.filter((u) => !done.has(u.unit));
}

const dirOfKey = (k: string) => k.slice(0, k.indexOf('#')).split('/').slice(0, -1).join('/');

/** Units of about 380 cards in path order; a directory moves whole to the next unit once the
 * current one holds half its size and the directory would not fit. */
export function groupByDir(keys: readonly string[]): string[][] {
  const groups: string[][] = [];
  for (const k of keys) {
    const last = groups[groups.length - 1];
    if (last && dirOfKey(last[0]) === dirOfKey(k)) last.push(k);
    else groups.push([k]);
  }
  const out: string[][] = [];
  let cur: string[] = [];
  for (const g of groups) {
    if (cur.length >= CARDS_PER_UNIT / 2 && cur.length + g.length > CARDS_PER_UNIT) {
      out.push(cur);
      cur = [];
    }
    for (const k of g) {
      if (cur.length >= CARDS_PER_UNIT) {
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

/** Labelled-needed rows of the prefiltered scope, ranked by shared use then size. */
function prefilter(keys: readonly string[], maxCards: number): string[] {
  const { db, lines } = sourceOf(ROOT);
  const units = resolveKeys(keys, db, lines);
  const fanIn = db.query(
    "select count(distinct s.file_path) c from edges e join nodes t on t.id = e.target join nodes s on s.id = e.source where e.kind = 'calls' and t.file_path = ? and t.name = ? and t.start_line = ?",
  );
  const ranked = units.flatMap((u) => {
    if (!u || u.end - u.line + 1 < 3) return [];
    if (['file', 'sql-file', 'css-file', 'ci-job'].includes(u.kind)) return [];
    const files = (fanIn.get(u.file, u.name, u.line) as { c: number } | null)?.c ?? 0;
    const domain = splitWords(u.name).some((w) => DOMAIN_NOUNS.has(w));
    if (files < 2 && domain) return [];
    return [{ key: u.key, files, domain, lines: u.end - u.line + 1 }];
  });
  ranked.sort(
    (a, b) =>
      b.files - a.files ||
      Number(a.domain) - Number(b.domain) ||
      b.lines - a.lines ||
      (a.key < b.key ? -1 : 1),
  );
  db.close();
  return ranked.slice(0, maxCards).map((r) => r.key);
}

function plan(o: {
  scope: string;
  max?: number;
  ref?: string;
  force: boolean;
  dir: string;
}): number {
  if (readSpend().length > 0 && !o.force) {
    console.error('plan: spend lines exist; pass --force to replace the plan');
    return 2;
  }
  const units: PlanUnit[] = [];
  if (o.ref) {
    const m = readJson<Manifest>(dataPath(ROOT, 'manifest.json'));
    for (const id of o.ref.split(',')) {
      const slice = m.slices.find((s) => s.id === id);
      if (!slice) throw new Error(`no slice ${id}`);
      const sk = readJson<SkeletonUnit[]>(dataPath(ROOT, 'skeleton', `${id}.json`));
      units.push({ unit: `R-${id}`, kind: 'ref', cards: sk.map((u) => u.id), files: slice.files });
    }
  } else {
    const rows = readIndex(o.dir).index.rows;
    const keys = rowKeys(rows).filter((_, i) => rows[i].label === '-');
    const chosen =
      o.scope === 'prefiltered' ? prefilter(keys, o.max ?? keys.length) : keys.slice(0, o.max);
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
  const replaced = (u: PlanUnit) =>
    o.ref ? units.some((n) => n.unit === u.unit) : u.kind === 'map';
  writeJson(PLAN, [...readPlan().filter((u) => !replaced(u)), ...units]);
  const cards = units.reduce((n, u) => n + u.cards.length, 0);
  console.log(`plan: ${units.length} units, ${cards} cards (${o.ref ? 'ref' : o.scope})`);
  return 0;
}

interface Baseline {
  hash: string;
  src: string;
}

/** Index rows at a commit, read from a throwaway `git archive` extract. */
function baseRows(base: string): Map<string, Baseline> {
  const tmp = join(RUNS, 'close-base');
  rmSync(tmp, { recursive: true, force: true });
  mkdirSync(tmp, { recursive: true });
  const rel = 'scripts/dedup/testdata/index';
  const r = Bun.spawnSync(['sh', '-c', `git archive ${base} ${rel} | tar -x -C ${tmp}`], {
    cwd: ROOT,
  });
  const out = new Map<string, Baseline>();
  if (r.exitCode !== 0 || !existsSync(join(tmp, rel))) return out;
  const { index } = readIndex(join(tmp, rel));
  rowKeys(index.rows).forEach((k, i) => {
    out.set(k, { hash: index.rows[i].hash, src: index.rows[i].src });
  });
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
    const was = old.get(keys[i]);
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
  const cards = queue.slice(0, batch);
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
      files: [...new Set(cards.map((k) => k.slice(0, k.indexOf('#'))))],
    });
  writeJson(PLAN, rest);
  console.log(
    `plan-close: ${fresh.length} new, ${lowered.length} changed; unit ${id} holds ${cards.length} cards, ${queue.length - cards.length} left for later closes`,
  );
  return 0;
}

function addExtra(kind: string, family: string | undefined): number {
  if (kind !== 'tune' && kind !== 'cluster') {
    console.error('add: tune or cluster');
    return 2;
  }
  if (kind === 'cluster' && !family) {
    console.error('add: cluster needs --family');
    return 2;
  }
  const plan0 = readPlan();
  const unit =
    kind === 'tune' ? `TUNE-${plan0.filter((u) => u.kind === 'tune').length + 1}` : `CL-${family}`;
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

function renderSimple(u: PlanUnit, dir: string): Rendered {
  const d = unitDir(u.unit);
  const out = join(d, 'out.json');
  const common = { treePath: ROOT, baseTree: ROOT, trailers: TRAILERS };
  let template: string;
  let vars: Record<string, string>;
  if (u.kind === 'tune') {
    template = 'vocab-tune.md';
    vars = {
      ...common,
      round: u.unit.replace('TUNE-', ''),
      inputKind: 'Intake',
      inputPath: join(dir, 'proposed.jsonl'),
      vocabularyPath: join(TOOL_DIR, 'vocabulary.json'),
      tuneNotesPath: join(d, 'tune-notes.md'),
    };
  } else {
    const family = u.unit.replace('CL-', '');
    const input = join(d, 'reduce');
    Bun.spawnSync(
      ['bun', join(TOOL_DIR, 'reduce.ts'), '--from-index', dir, '--out', input, '--samples', '1'],
      {
        cwd: ROOT,
      },
    );
    template = 'cluster.md';
    vars = { ...common, family, outPath: out, inputPath: join(input, `labels-${family}.json`) };
  }
  const prompt = join(d, 'prompt.md');
  writeText(prompt, render(promptTemplate(template), vars));
  return { unit: u.unit, kind: u.kind, model: 'opus', prompt, out };
}

function renderCardUnit(u: PlanUnit): Rendered {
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
    const resolved = resolveKeys(u.cards, db, lines).filter((c): c is CardUnit => c !== null);
    cards = resolved.map((c, i) => ({ ...c, n: i + 1 }));
    text = renderCards(resolved, { lines, db });
    db.close();
  }
  const cardsPath = join(d, 'cards.md');
  const out = join(d, 'out.jsonl');
  writeText(cardsPath, text);
  writeJson(join(d, 'cards.json'), cards);
  const prompt = join(d, 'prompt.md');
  writeText(
    prompt,
    render(promptTemplate('map-lean.md'), {
      unit: u.unit,
      projectPath: tree,
      rulesProd: join(TOOL_DIR, 'prompts', 'map-prod.md'),
      rulesTest: join(TOOL_DIR, 'prompts', 'map-test.md'),
      vocabularyPath: join(TOOL_DIR, 'vocabulary.json'),
      cardsPath,
      outPath: out,
      closeNote: u.kind === 'close' ? '\n- Never propose new terms: `p` is always null.' : '',
    }),
  );
  return { unit: u.unit, kind: u.kind, model: 'opus', prompt, out };
}

function next(dir: string): number {
  const plan0 = readPlan();
  const spend = readSpend();
  const budget = readBudget();
  const chapter = chapterName();
  const sums = sumFresh(spend, chapter);
  const pending = pendingUnits(plan0, spend);
  const unit = pending.find((u) => existsSync(join(unitDir(u.unit), 'prompt.md'))) ?? pending[0];
  if (!unit) {
    console.log('none');
    return 0;
  }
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
  const simple = unit.kind === 'tune' || unit.kind === 'cluster';
  // An in-flight unit (rendered, not ingested) is printed again, never re-rendered.
  const r: Rendered =
    existsSync(join(d, 'prompt.md')) && !simple
      ? {
          unit: unit.unit,
          kind: unit.kind,
          model: 'opus',
          prompt: join(d, 'prompt.md'),
          out: join(d, 'out.jsonl'),
        }
      : simple
        ? renderSimple(unit, dir)
        : renderCardUnit(unit);
  console.log(JSON.stringify(r));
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
        if (kind === 'close') problems.push(`${where}: proposals are refused in close units`);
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

/** Audit of an agent transcript: discovery done, nothing written outside `out`, no VCS write. */
export function auditTranscript(text: string, out: string, project: string): string[] {
  const problems: string[] = [];
  const explore = toolCalls(text, /./, /codegraph_explore/);
  if (!explore.some((c) => c.input.includes(project)))
    problems.push(`no codegraph_explore with projectPath ${project}`);
  for (const c of toolCalls(text, /./, /^(Edit|Write|NotebookEdit)$/))
    if (!c.input.includes(out)) problems.push(`${c.name} outside ${out}`);
  if (toolCalls(text, /git\s+(commit|push)/, /^Bash$/).length > 0)
    problems.push('git commit or push');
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
  runCg(ROOT, ['sync']);
  const { db, lines } = sourceOf(ROOT);
  const now = resolveKeys(
    cards.map((c) => c.key),
    db,
    lines,
  );
  db.close();
  let written = 0;
  const proposals: string[] = [];
  for (const e of entries) {
    const c = cards[e.i - 1];
    const i = at.get(c.key);
    const cur = now[e.i - 1];
    // A unit that changed since the card was rendered stays unlabelled.
    if (i === undefined || !cur || cur.hash !== c.hash) continue;
    Object.assign(parsed.index.rows[i], {
      label: e.l,
      src: e.g === 1 ? 'G' : 'F',
      hash: c.hash,
      desc: e.b,
      line: cur.line,
    });
    written += 1;
    if (e.p) proposals.push(JSON.stringify({ key: c.key, label: e.l, proposed: e.p }));
  }
  writeIndex(dir, parsed.index as Index);
  if (proposals.length > 0)
    appendFileSync(join(dir, 'proposed.jsonl'), `${proposals.join('\n')}\n`);
  console.log(
    `ingest: ${written} of ${entries.length} rows written, ${entries.length - written} left unlabelled, ${proposals.length} proposals`,
  );
  return written;
}

function ingest(unit: string, transcript: string, dir: string): number {
  const u = readPlan().find((x) => x.unit === unit);
  if (!u || !existsSync(transcript)) {
    console.error(`ingest: no unit ${unit} or transcript ${transcript}`);
    return 2;
  }
  const d = unitDir(unit);
  const out = join(d, u.kind === 'tune' || u.kind === 'cluster' ? 'out.json' : 'out.jsonl');
  const text = readFileSync(transcript, 'utf8');
  const usage = sumUsage(text);
  const line: SpendLine = {
    unit,
    kind: u.kind,
    chapter: chapterName(),
    model: usage.model,
    agent: basename(transcript).replace(/^agent-|\.jsonl$/g, ''),
    fresh: usage.fresh,
    total: usage.total,
    steps: usage.steps,
    seconds: usage.seconds,
    cards: u.cards.length,
  };
  const project = u.kind === 'ref' ? BASE_TREE : ROOT;
  const compact =
    u.kind === 'tune' || u.kind === 'cluster'
      ? null
      : existsSync(out)
        ? checkCompact(readFileSync(out, 'utf8'), readCards(unit).length, u.kind, loadVocabulary())
        : null;
  const problems = [
    ...auditTranscript(text, out, project),
    ...(compact?.problems ?? (u.kind === 'tune' || u.kind === 'cluster' ? [] : ['no output file'])),
  ];
  mkdirSync(SPEND_DIR, { recursive: true });
  if (problems.length > 0) {
    appendFileSync(SPEND, `${JSON.stringify({ ...line, discarded: true })}\n`);
    rmSync(out, { force: true });
    for (const p of problems.slice(0, 20)) console.error(`ingest: ${p}`);
    console.error(
      `ingest: ${unit} discarded; it stays pending, spend ${usage.fresh} fresh counted`,
    );
    return 1;
  }
  if (compact) {
    if (u.kind === 'ref') ingestRef(unit, compact.entries);
    else ingestRows(unit, compact.entries, dir);
  }
  appendFileSync(SPEND, `${JSON.stringify(line)}\n`);
  console.log(`ingest: ${unit} ${usage.fresh} fresh, ${usage.total} total, ${usage.steps} steps`);
  console.log(
    `git add scripts/dedup/testdata/{index,spend,calibration} && git commit -m "chore(dedup): index ${unit}"`,
  );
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
      ? Math.round(spend.filter((s) => !s.discarded).reduce((n, s) => n + s.fresh, 0) / doneCards)
      : 0;
  console.log(
    `status: ${plan0.length - pending.length} units done, ${pending.length} pending; ${doneCards} cards done, ${pendCards} pending`,
  );
  console.log(
    `status: fresh ${sums.total}/${budget.total}; ${[...sums.kinds].map(([k, n]) => `${k} ${n}${budget.kinds[k] ? `/${budget.kinds[k]}` : ''}`).join(', ')}`,
  );
  console.log(`status: close this chapter ${sums.closeHere}/${budget.close.cap}`);
  console.log(`status: fresh per card ${perCard}, projected remaining ${perCard * pendCards}`);
  return 0;
}

function main(): number {
  const { values: o } = parseArgs({
    options: {
      plan: { type: 'boolean', default: false },
      'plan-close': { type: 'boolean', default: false },
      scope: { type: 'string', default: 'all' },
      'max-cards': { type: 'string' },
      ref: { type: 'string' },
      force: { type: 'boolean', default: false },
      add: { type: 'string' },
      family: { type: 'string' },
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
    if (o['plan-close']) return planClose(dir);
    if (o.add) return addExtra(o.add, o.family);
    if (o.next) return next(dir);
    if (o.status) return status();
    if (o.check) return check(o.check);
    if (o.ingest) {
      if (!o.transcript) {
        console.error('ingest: needs --transcript');
        return 2;
      }
      return ingest(o.ingest, resolve(o.transcript), dir);
    }
  } catch (e) {
    console.error(`mapper: ${(e as Error).message}`);
    return 2;
  }
  console.error(
    'usage: dup:map:run --plan | --plan-close | --add | --next | --check <unit> | --ingest <unit> | --status',
  );
  return 2;
}

if (import.meta.main) process.exit(main());
