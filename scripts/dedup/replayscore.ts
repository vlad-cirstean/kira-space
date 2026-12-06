#!/usr/bin/env bun
/**
 * Replay runs, judge and scoring (a, a3).
 *   bun scripts/dedup/replayscore.ts --ingest <case> <arm> --transcript <file>... [--retry]
 * [--allow-leak]
 *   bun scripts/dedup/replayscore.ts --pilot            checks and re-projection after the first 4
 * cases
 *   bun scripts/dedup/replayscore.ts --plan-judge       pooled reuse entries outside T, 4 cases a
 * batch
 *   bun scripts/dedup/replayscore.ts --ingest-judge     checks judge files against the entry maps
 *   bun scripts/dedup/replayscore.ts --score            a/results.json (a3 when stub runs exist)
 * Plans live in <runs>/<case>.<arm>.md and end with a fenced `reuse-decl` JSON block.
 */
import { createHash } from 'node:crypto';
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { parseArgs } from 'node:util';
import { readJson, runCmd, seededRandom, shuffled, writeJson } from './config';
import {
  BASE_SHA,
  HISTORY,
  p808,
  RUNS,
  readUnits,
  rel,
  upsertUnits,
  writeText,
} from './p808common';
import { checkUnitFile } from './p808validate';
import { type Case, type Def, loadCases } from './replay';
import { auditProblems, readSpend, sumUsage, toolCalls } from './usage';

export const ARMS_A = ['base', 'map', 'stub'] as const;
export type ArmA = (typeof ARMS_A)[number];
const JUDGE_CASES = 4;

export interface ReuseEntry {
  symbol: string;
  for: string;
}
export interface Decl {
  reuse: ReuseEntry[];
  new: { file: string; name: string; purpose: string }[];
}
export interface RunRow {
  case: string;
  arm: ArmA;
  parse: 'first' | 'retry' | 'fail';
  planHash: string;
  plan: string;
  reuse: ReuseEntry[];
  new: Decl['new'];
  hits: string[];
  seen: string[];
  decoyReused: string[];
  hallucinated: string[];
  judged: ReuseEntry[];
  usage: { fresh: number; total: number; steps: number; seconds: number; findCalls: number };
  leak?: string[];
}

/** Last fenced `reuse-decl` block of a plan, parsed; throws with the reason. */
export function parseDecl(plan: string): Decl {
  const blocks = [...plan.matchAll(/```reuse-decl\s*\n([\s\S]*?)```/g)];
  if (blocks.length === 0) throw new Error('no fenced reuse-decl block');
  const d = JSON.parse(blocks[blocks.length - 1][1]) as Decl;
  if (!Array.isArray(d.reuse) || !Array.isArray(d.new))
    throw new Error('reuse and new must be arrays');
  for (const r of d.reuse)
    if (typeof r.symbol !== 'string' || !r.symbol.includes('#'))
      throw new Error(`bad reuse symbol ${JSON.stringify(r)}`);
  return d;
}

const split = (symbol: string) => ({
  file: symbol.slice(0, symbol.indexOf('#')),
  name: symbol.slice(symbol.indexOf('#') + 1),
});
const base = (p: string) => p.split('/').pop();
const matches = (e: ReuseEntry, d: Def): boolean => {
  const s = split(e.symbol);
  return s.name === d.name && (s.file === d.file || base(s.file) === base(d.file));
};

/** True when the name is not in the file at `pre` (a missing file counts as absent). */
async function absentAt(pre: string, e: ReuseEntry): Promise<boolean> {
  const s = split(e.symbol);
  const out = await runCmd(
    ['git', 'grep', '-c', '-w', '-F', '-e', s.name, pre, '--', s.file],
    HISTORY,
    {
      okCodes: [0, 1],
    },
  ).catch(() => '');
  return out.trim() === '';
}

export async function scoreRun(c: Case, decl: Decl | null, plan: string) {
  const reuse = decl?.reuse ?? [];
  const hits =
    c.kind === 'positive'
      ? c.targets.filter((t) => reuse.some((e) => matches(e, t))).map((t) => t.id)
      : [];
  const seen =
    c.kind === 'positive'
      ? c.targets
          .filter((t) => !hits.includes(t.id) && new RegExp(`\\b${t.name}\\b`).test(plan))
          .map((t) => t.id)
      : [];
  const decoyReused =
    c.kind === 'negative'
      ? c.targets.filter((t) => reuse.some((e) => matches(e, t))).map((t) => t.id)
      : [];
  const hallucinated: string[] = [];
  const judged: ReuseEntry[] = [];
  for (const e of reuse) {
    if (await absentAt(c.pre, e)) hallucinated.push(e.symbol);
    else if (!c.targets.some((t) => matches(e, t))) judged.push(e);
  }
  return { hits, seen, decoyReused, hallucinated, judged };
}

const sha = (s: string) => createHash('sha1').update(s).digest('hex').slice(0, 12);
const planPath = (c: string, arm: string) => join(RUNS, `${c}.${arm}.md`);
const runPath = (c: string, arm: string) => p808('a', 'runs', `${c}.${arm}.json`);

async function ingest(
  caseId: string,
  arm: ArmA,
  files: string[],
  retry: boolean,
  allowLeak: boolean,
): Promise<number> {
  const c = loadCases().find((x) => x.case === caseId);
  if (!c || files.length === 0) {
    console.error('replayscore: unknown case or no transcript');
    return 2;
  }
  const texts = files.map((f) => readFileSync(f, 'utf8'));
  const leak = texts.flatMap((t) => auditProblems(t, 'a'));
  if (leak.length > 0 && !allowLeak) {
    console.error(
      `replayscore: leak audit failed for ${caseId}.${arm}:\n${leak.join('\n')}\nDiscard ${planPath(caseId, arm)}, log spend with --discarded, rerun once.`,
    );
    return 1;
  }
  const plan = existsSync(planPath(caseId, arm)) ? readFileSync(planPath(caseId, arm), 'utf8') : '';
  let decl: Decl | null = null;
  try {
    decl = parseDecl(plan);
  } catch (e) {
    if (!retry) {
      console.error(
        `replayscore: ${caseId}.${arm} unparseable (${(e as Error).message}); rerun the planner once with this error appended, then --ingest with --retry`,
      );
      return 1;
    }
  }
  const usage = texts.map(sumUsage).reduce(
    (a, u) => ({
      fresh: a.fresh + u.fresh,
      total: a.total + u.total,
      steps: a.steps + u.steps,
      seconds: a.seconds + u.seconds,
    }),
    { fresh: 0, total: 0, steps: 0, seconds: 0 },
  );
  const findCalls = texts.reduce(
    (n, t) => n + toolCalls(t, /scripts\/dedup\/find\.ts/, /^Bash$/).length,
    0,
  );
  const row: RunRow = {
    case: caseId,
    arm,
    parse: decl ? (retry ? 'retry' : 'first') : 'fail',
    planHash: sha(plan),
    plan,
    reuse: decl?.reuse ?? [],
    new: decl?.new ?? [],
    ...(await scoreRun(c, decl, plan)),
    usage: { ...usage, findCalls },
    ...(leak.length > 0 ? { leak } : {}),
  };
  writeJson(runPath(caseId, arm), row);
  console.log(
    `replayscore: ${caseId}.${arm} parse ${row.parse}, hits ${row.hits.length}, fresh ${usage.fresh}, find calls ${findCalls}`,
  );
  return 0;
}

const loadRuns = (arm: ArmA): Map<string, RunRow> =>
  new Map(
    loadCases()
      .filter((c) => existsSync(runPath(c.case, arm)))
      .map((c) => [c.case, readJson<RunRow>(runPath(c.case, arm))] as const),
  );

const median = (xs: number[]): number => {
  const s = [...xs].sort((a, b) => a - b);
  return s.length === 0
    ? 0
    : s.length % 2
      ? s[(s.length - 1) / 2]
      : (s[s.length / 2 - 1] + s[s.length / 2]) / 2;
};
const r3 = (v: number) => Math.round(v * 1000) / 1000;

/** One-sided exact sign test: P(X >= wins) for X ~ Binomial(wins + losses, 1/2). */
export function signTest(wins: number, losses: number): number {
  const n = wins + losses;
  if (n === 0) return 1;
  let c = 1;
  let tail = 0;
  for (let k = 0; k <= n; k++) {
    if (k > 0) c = (c * (n - k + 1)) / k;
    if (k >= wins) tail += c;
  }
  return r3(tail / 2 ** n);
}

export function pilot(): number {
  const first = loadCases()
    .filter((c) => c.kind === 'positive')
    .slice(0, 4);
  const spend = readSpend().filter((s) => s.exp === 'a');
  const rows = first.flatMap((c) =>
    (['base', 'map'] as const).map((a) =>
      existsSync(runPath(c.case, a)) ? readJson<RunRow>(runPath(c.case, a)) : null,
    ),
  );
  const have = rows.filter((r): r is RunRow => r !== null);
  const parsedFirst = have.filter((r) => r.parse === 'first').length;
  const leaks = have.filter((r) => r.leak).length;
  const mean = have.reduce((a, r) => a + r.usage.fresh, 0) / Math.max(1, have.length);
  const cases = loadCases();
  const authors = spend
    .filter((s) => s.unit.startsWith('a:author'))
    .reduce((a, s) => a + s.fresh, 0);
  const judge = 600_000;
  const cap = 10_000_000;
  const perCase = 2 * mean;
  const room = Math.floor((cap - authors - judge) / Math.max(1, perCase));
  const allowedPositive = Math.min(
    cases.filter((c) => c.kind === 'positive').length,
    room - cases.filter((c) => c.kind === 'negative').length,
  );
  const projected = cases.length * perCase + authors + judge;
  console.log(
    `pilot: ${have.length} runs, parse first time ${parsedFirst} of ${have.length} (need 7 of 8), leaks ${leaks}, mean fresh ${Math.round(mean)}`,
  );
  console.log(
    `pilot: projected ${Math.round(projected)} vs cap ${cap}; positives allowed ${allowedPositive}${allowedPositive < 20 ? ' (below 20: (a) stops, "not run, projected n")' : ''}`,
  );
  return have.length === 8 && parsedFirst >= 7 && leaks === 0 ? 0 : 1;
}

interface JudgeMap {
  batch: string;
  entries: { entry: string; case: string; arm: ArmA; symbol: string }[];
}

async function symbolCode(c: Case, symbol: string): Promise<string> {
  const s = split(symbol);
  const text = await runCmd(['git', 'show', `${c.pre}:${s.file}`], HISTORY).catch(() => '');
  const lines = text.split('\n');
  const at = lines.findIndex(
    (l) =>
      new RegExp(`\\b${s.name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}\\b`).test(l) &&
      /func|function|const|let|class|\(/.test(l),
  );
  return `${s.file}:${at + 1}\n${lines.slice(Math.max(0, at), at + 60).join('\n')}`;
}

async function planJudge(): Promise<number> {
  const cases = loadCases();
  const batches: JudgeMap[] = [];
  const units: { unit: string; paths: string[]; model: string; step: string }[] = [];
  for (let i = 0; i * JUDGE_CASES < cases.length; i++) {
    const group = cases.slice(i * JUDGE_CASES, (i + 1) * JUDGE_CASES);
    const pool = group.flatMap((c) =>
      ARMS_A.flatMap((arm) =>
        existsSync(runPath(c.case, arm))
          ? readJson<RunRow>(runPath(c.case, arm)).judged.map((e) => ({ c, arm, e }))
          : [],
      ),
    );
    if (pool.length === 0) continue;
    const batch = `J${i + 1}`;
    const order = shuffled(pool, seededRandom(`${BASE_SHA}:judge:${batch}`));
    const items: {
      entry: string;
      case: string;
      card: string;
      for: string;
      code: string;
      worktree: string;
    }[] = [];
    const letters = new Map(
      readUnits()
        .filter((u) => /^a:[AN]\d+:base$/.test(u.unit))
        .map((u) => [u.unit.split(':')[1], u.stream.toLowerCase()]),
    );
    const map: JudgeMap = { batch, entries: [] };
    for (const [n, p] of order.entries()) {
      const entry = `${batch}-${String(n + 1).padStart(2, '0')}`;
      const cardFile = p808('a', 'cards', `${p.c.case}.md`);
      items.push({
        entry,
        case: p.c.case,
        card: existsSync(cardFile) ? readFileSync(cardFile, 'utf8') : p.c.subject,
        for: p.e.for,
        code: await symbolCode(p.c, p.e.symbol),
        worktree: join(RUNS, '..', `p808-case-${letters.get(p.c.case)}`),
      });
      map.entries.push({ entry, case: p.c.case, arm: p.arm, symbol: p.e.symbol });
    }
    writeJson(p808('a', 'judge', `${batch}.map.json`), map);
    writeText(
      join(RUNS, 'judge', `${batch}.json`),
      `${JSON.stringify({ cases: group.map((c) => c.case), items }, null, 2)}\n`,
    );
    batches.push(map);
    units.push({
      unit: `a:judge${i + 1}`,
      paths: [rel('a', 'judge', `${batch}.json`)],
      model: 'opus',
      step: 'judge',
    });
  }
  upsertUnits('a', units);
  console.log(
    `replayscore: ${batches.length} judge batches, ${batches.reduce((n, b) => n + b.entries.length, 0)} entries`,
  );
  return 0;
}

function ingestJudge(): number {
  let bad = 0;
  for (const f of existsSync(p808('a', 'judge')) ? readdirJudge() : []) {
    const map = readJson<JudgeMap>(p808('a', 'judge', `${f}.map.json`));
    const problems = checkUnitFile(
      'judge',
      p808('a', 'judge', `${f}.json`),
      map.entries.map((e) => e.entry),
    );
    for (const p of problems) {
      console.error(`judge ${f}: ${p}`);
      bad += 1;
    }
  }
  return bad > 0 ? 1 : 0;
}

const readdirJudge = (): string[] =>
  readdirSync(p808('a', 'judge'))
    .filter((n) => /^J\d+\.map\.json$/.test(n))
    .map((n) => n.replace('.map.json', ''));

/** Unfit verdicts per run, from the judge files. */
function unfitByRun(): Map<string, string[]> {
  const out = new Map<string, string[]>();
  for (const b of existsSync(p808('a', 'judge')) ? readdirJudge() : []) {
    const map = readJson<JudgeMap>(p808('a', 'judge', `${b}.map.json`));
    const file = p808('a', 'judge', `${b}.json`);
    if (!existsSync(file)) continue;
    const verdict = new Map(
      readJson<{ entry: string; fit: string }[]>(file).map((r) => [r.entry, r.fit]),
    );
    for (const e of map.entries)
      if (verdict.get(e.entry) === 'unfit')
        out.set(`${e.case}.${e.arm}`, [...(out.get(`${e.case}.${e.arm}`) ?? []), e.symbol]);
  }
  return out;
}

const rate = (rows: readonly RunRow[]) =>
  rows.length === 0 ? 0 : rows.filter((r) => r.hits.length > 0).length / rows.length;

function wrongOf(rows: readonly RunRow[], unfit: Map<string, string[]>) {
  const halluc = rows.reduce((n, r) => n + r.hallucinated.length, 0);
  const decoy = rows.filter((r) => r.decoyReused.length > 0).length;
  const unf = rows.reduce((n, r) => n + (unfit.get(`${r.case}.${r.arm}`)?.length ?? 0), 0);
  return { hallucinated: halluc, unfit: unf, decoyReuse: decoy, total: halluc + unf + decoy };
}

interface Pair {
  w: number;
  l: number;
  p: number;
}

function pairs(a: Map<string, RunRow>, b: Map<string, RunRow>, ids: readonly string[]): Pair {
  const w = ids.filter(
    (id) => (a.get(id)?.hits.length ?? 0) > 0 && !(b.get(id)?.hits.length ?? 0),
  ).length;
  const l = ids.filter(
    (id) => !(a.get(id)?.hits.length ?? 0) && (b.get(id)?.hits.length ?? 0) > 0,
  ).length;
  return { w, l, p: signTest(w, l) };
}

function score(): number {
  const cases = loadCases();
  const base = loadRuns('base');
  const map = loadRuns('map');
  const stub = loadRuns('stub');
  const ok = (m: Map<string, RunRow>, id: string) => m.has(id) && !m.get(id)?.leak;
  const both = cases.filter((c) => ok(base, c.case) && ok(map, c.case));
  const pos = both.filter((c) => c.kind === 'positive').map((c) => c.case);
  const neg = both.filter((c) => c.kind === 'negative').map((c) => c.case);
  if (pos.length === 0) {
    console.error('replayscore: no positive case with base and map runs');
    return 1;
  }
  const unfit = unfitByRun();
  const pick = (m: Map<string, RunRow>, ids: readonly string[]) =>
    ids.map((id) => m.get(id) as RunRow);
  const ratio = (key: 'fresh' | 'steps') =>
    r3(
      median(
        both.map(
          (c) =>
            (map.get(c.case) as RunRow).usage[key] /
            Math.max(1, (base.get(c.case) as RunRow).usage[key]),
        ),
      ),
    );
  const baseRate = rate(pick(base, pos));
  const mapRate = rate(pick(map, pos));
  const { w, l, p } = pairs(map, base, pos);
  const wrong = {
    base: wrongOf(
      pick(
        base,
        both.map((c) => c.case),
      ),
      unfit,
    ),
    map: wrongOf(
      pick(
        map,
        both.map((c) => c.case),
      ),
      unfit,
    ),
  };
  const harm = {
    freshRatio: ratio('fresh'),
    stepsRatio: ratio('steps'),
    wrongDelta: wrong.map.total - wrong.base.total,
    decoyMap: wrong.map.decoyReuse,
    decoyOf: neg.length,
  };
  const checks = {
    lift: mapRate - baseRate >= 0.15 && p <= 0.1,
    room: baseRate <= 0.8,
    harm:
      harm.freshRatio <= 1.2 &&
      harm.stepsRatio <= 1.2 &&
      harm.wrongDelta <= 1 &&
      harm.decoyMap <= 1,
  };
  const results = {
    cases: {
      positive: pos.length,
      negative: neg.length,
      granularityChapter: cases.filter((c) => c.granularity === 'chapter').length,
    },
    excludedForLeak: cases
      .filter((c) => base.get(c.case)?.leak || map.get(c.case)?.leak)
      .map((c) => c.case),
    reuseRate: { base: r3(baseRate), map: r3(mapRate), lift: r3(mapRate - baseRate) },
    discordant: { w, l, p },
    median: {
      freshBase: median(
        pick(
          base,
          both.map((c) => c.case),
        ).map((r) => r.usage.fresh),
      ),
      freshMap: median(
        pick(
          map,
          both.map((c) => c.case),
        ).map((r) => r.usage.fresh),
      ),
      stepsBase: median(
        pick(
          base,
          both.map((c) => c.case),
        ).map((r) => r.usage.steps),
      ),
      stepsMap: median(
        pick(
          map,
          both.map((c) => c.case),
        ).map((r) => r.usage.steps),
      ),
    },
    harm,
    wrong,
    findCalls: both.reduce((n, c) => n + (map.get(c.case) as RunRow).usage.findCalls, 0),
    parseFailures: [...base.values(), ...map.values()].filter((r) => r.parse === 'fail').length,
    thresholds: { lift: 0.15, p: 0.1, room: 0.8, ratio: 1.2, wrongDelta: 1, decoy: 1 },
    checks,
    verdict: Object.values(checks).every(Boolean) ? 'PASS' : 'FAIL',
    a3: null as null | Record<string, unknown>,
  };
  const withStub = pos.filter((id) => ok(stub, id));
  if (withStub.length === pos.length) {
    const sm = pairs(map, stub, pos);
    const stubRate = rate(pick(stub, pos));
    results.a3 = {
      reuseRate: { map: r3(mapRate), stub: r3(stubRate) },
      discordant: sm,
      verdict: mapRate - stubRate >= 0.1 && sm.w > sm.l ? 'PASS' : 'FAIL',
    };
  }
  writeJson(p808('a', 'results.json'), results);
  console.log(
    `replayscore: ${results.verdict}, reuse base ${results.reuseRate.base} map ${results.reuseRate.map}, w ${w} l ${l} p ${p}`,
  );
  return 0;
}

async function main(): Promise<number> {
  const { values: o, positionals } = parseArgs({
    options: {
      ingest: { type: 'boolean', default: false },
      pilot: { type: 'boolean', default: false },
      'plan-judge': { type: 'boolean', default: false },
      'ingest-judge': { type: 'boolean', default: false },
      score: { type: 'boolean', default: false },
      transcript: { type: 'string', multiple: true },
      retry: { type: 'boolean', default: false },
      'allow-leak': { type: 'boolean', default: false },
    },
    allowPositionals: true,
  });
  if (o.ingest)
    return ingest(
      positionals[0],
      positionals[1] as ArmA,
      o.transcript ?? [],
      o.retry,
      o['allow-leak'],
    );
  if (o.pilot) return pilot();
  if (o['plan-judge']) return planJudge();
  if (o['ingest-judge']) return ingestJudge();
  if (o.score) return score();
  console.error(
    'usage: replayscore.ts --ingest <case> <arm> --transcript <file>... | --pilot | --plan-judge | --ingest-judge | --score',
  );
  return 2;
}

if (import.meta.main) process.exit(await main());
