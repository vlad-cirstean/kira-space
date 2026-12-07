#!/usr/bin/env bun
/**
 * Feature-duplication pilot: module cards, map arm, controls, dossiers, and the survey and
 * judge units. Spend lines go to the shared `testdata/spend/index.jsonl` (kinds `survey`,
 * `feature`); data lives in `testdata/features/` and the ledger `testdata/features.json`.
 *   bun run dup:features --cards [--rev <rev> | --tree <dir>] [--lang go|ts] [--out <file>]
 *   bun run dup:features --candidates [--cut <cos>]    map arm, writes features/map.json
 *   bun run dup:features --control                     file-watch control, writes the ledger
 *   bun run dup:features --plan                        units: survey S001, S002, judges D<nnn>
 *   bun run dup:features --dossier <family id>
 *   bun run dup:features --next [--unit <id>] | --check <unit> | --status
 *   bun run dup:features --ingest <unit> (--agent <id> | --transcript <jsonl>)
 * Orchestrator loop as `dup:sweep`: `--next`, spawn the Opus agent on the printed prompt,
 * `--check`, `--ingest`, commit the printed line. One agent at a time; kill an agent past
 * `hardStop` fresh.
 */
import { Database } from 'bun:sqlite';
import { appendFileSync, existsSync, mkdirSync, readFileSync, rmSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { parseArgs } from 'node:util';
import { defaultDir, embedText, indexSha, type Row, readIndex } from './capindex';
import {
  byCodepoint,
  dataPath,
  git,
  ROOT,
  readJson,
  resolveRev,
  tryJson,
  writeJson,
} from './config';
import { extractUnits } from './families';
import { type Cand, finalize, jaccard, type Pool, type Raw, s1, s2, s3, s4, sha8 } from './featarm';
import {
  type Call,
  guardOf,
  loadCalls,
  type Module,
  renderCard,
  renderCards,
  revSource,
  type Scan,
  scanSource,
  treeSource,
  usesOf,
} from './featscan';
import {
  auditTranscript,
  chapterName,
  openIngest,
  type PlanUnit,
  pendingUnits,
  pickUnit,
  RUNS,
  readBudget,
  readSpend,
  SPEND,
  SPEND_DIR,
  sumFresh,
  transcriptOf,
} from './mapper';
import { promptTemplate, render, writeText } from './p808common';
import { installReady, loadVectors, textHash } from './vectors';
import { splitWords } from './words';

const FEAT = dataPath(ROOT, 'features');
const LEDGER = dataPath(ROOT, 'features.json');
const MAP = join(FEAT, 'map.json');
const SEEDS = join(FEAT, 'seeds.json');
const POOL = join(FEAT, 'families.json');
const UNITS = join(FEAT, 'units.json');
const SURVEY_OUT = join(FEAT, 'survey');
const VERDICTS = join(FEAT, 'verdicts');

const PRE_SEAM = '03d33b5ca^';
const FSNOTIFY = 'github.com/fsnotify/fsnotify';
/** Packages the plan names as importing fsnotify before the seam. */
const WATCH_PACKAGES = [
  'apps/kira-space/internal/ade',
  'apps/kira-space/internal/gitclient',
  'apps/kira-space/internal/gitsession',
  'internal/configfs',
];
const TOP = 12;
const DEFAULT_CUT = 0.93;
const DOSSIER_BYTES = 40_000;
const KEY_UNITS = 6;
const MODEL = 'opus';
/** Fresh tokens an agent may spend before the orchestrator kills it. */
const HARD_STOP = 250_000;
const PROJECTION: Record<string, number> = { survey: 250_000, feature: 200_000 };
const CONTROL_SURVEY_MAX = 200_000;

const unitDir = (unit: string) => join(RUNS, unit);

interface Seed {
  id: string;
  lang: 'go' | 'ts';
  packages: string[];
}

export interface Family {
  id: string;
  lang: 'go' | 'ts';
  packages: string[];
  arms: string[];
  signals: string[];
  caps: string[];
  words: string[];
  rank: number;
}

interface FeatUnit extends PlanUnit {
  /** Control survey unit: cards of this revision. */
  rev?: string;
  family?: string;
}

const readUnits = (): FeatUnit[] => (existsSync(UNITS) ? readJson<FeatUnit[]>(UNITS) : []);
const readPool = (): Family[] => (existsSync(POOL) ? readJson<Family[]>(POOL) : []);

interface Head {
  scan: Scan;
  calls: Call[] | null;
}

function head(): Head {
  const scan = scanSource(treeSource(ROOT));
  return { scan, calls: loadCalls(scan, ROOT) };
}

// Map arm.

function spansOf(): (file: string, line: number) => number {
  const path = join(ROOT, '.codegraph', 'codegraph.db');
  const spans = new Map<string, number>();
  if (existsSync(path)) {
    const db = new Database(path, { readonly: true });
    for (const r of db
      .query(
        "select file_path f, start_line s, end_line e from nodes where kind in ('function','method','component','class','struct')",
      )
      .all() as { f: string; s: number; e: number }[])
      spans.set(`${r.f}:${r.s}`, r.e - r.s + 1);
    db.close();
  }
  return (file, line) => spans.get(`${file}:${line}`) ?? 10;
}

function vectorOf(): (r: Row) => Float32Array | undefined {
  if (!installReady()) throw new Error('vectors: run bun run dup:vectors');
  const have = loadVectors();
  return (r) => have.get(textHash(embedText(r)));
}

interface MapFile {
  index: string;
  cut: number;
  counts: Record<string, number>;
  broad: string[];
  seamOnly: Record<string, string[]>;
  guarded: Pool['guarded'];
  consumers: Pool['consumers'];
  candidates: Cand[];
}

function mapArm(h: Head, cut: number): MapFile {
  const dir = defaultDir();
  const { index } = readIndex(dir);
  const one = s1(h.scan);
  const two = s2(h.scan, h.calls);
  const three = s3(h.scan, index.rows, spansOf());
  const four = s4(h.scan, index.rows, vectorOf(), cut);
  const raws: Raw[] = [...one.raws, ...two, ...three.raws, ...four];
  const pool = finalize(h.scan, raws, h.calls);
  return {
    index: indexSha(dir),
    cut,
    counts: {
      s1: one.raws.length,
      s2: two.length,
      s3: three.raws.length,
      s4: four.length,
      candidates: pool.candidates.length,
      guarded: pool.guarded.length,
      consumers: pool.consumers.length,
    },
    broad: [...one.broad.map((b) => `s1 ${b}`), ...three.broad.map((b) => `s3 ${b}`)],
    seamOnly: one.seamOnly,
    guarded: pool.guarded,
    consumers: pool.consumers,
    candidates: pool.candidates,
  };
}

const shortDir = (d: string) => d.replace(/^apps\/kira-space\//, '');

function candidatesCommand(cut: number): number {
  const m = mapArm(head(), cut);
  writeJson(MAP, m);
  console.log(
    `candidates: s1 ${m.counts.s1}, s2 ${m.counts.s2}, s3 ${m.counts.s3}, s4 ${m.counts.s4} raw; ${m.counts.candidates} unguarded, ${m.counts.guarded} guarded, ${m.counts.consumers} consumers of one member seam, ${m.broad.length} too broad`,
  );
  for (const c of m.candidates.slice(0, TOP))
    console.log(
      `${c.id} ${c.lang} rank ${c.rank} ${c.packages.length} modules: ${c.packages.map(shortDir).join(' ')}\n   ${c.signals[0].slice(0, 110)} (+${c.signals.length - 1})`,
    );
  return 0;
}

// Controls.

interface ControlHit {
  found: boolean;
  rank: number | null;
  candidate: string | null;
  signals: string[];
}

function hitFor(pool: Pool, has: (c: Cand) => boolean): ControlHit {
  const at = pool.candidates.findIndex(has);
  const c = pool.candidates[at];
  return {
    found: at >= 0 && at < TOP,
    rank: at >= 0 ? at + 1 : null,
    candidate: c?.id ?? null,
    signals: c ? c.signals.slice(0, 4) : [],
  };
}

/** S1 and S2 only: the index and CodeGraph db do not exist for an old tree. */
function oldPools(rev: string): { scan: Scan; s1: Pool; s2: Pool; both: Pool } {
  const scan = scanSource(revSource(rev));
  const a = s1(scan).raws;
  const b = s2(scan, null);
  return {
    scan,
    s1: finalize(scan, a, null),
    s2: finalize(scan, b, null),
    both: finalize(scan, [...a, ...b], null),
  };
}

/** Found when S1 alone ranks the capability's family in its top 12; S2 and union are reported. */
function controlHit(rev: string, cap: string) {
  const old = oldPools(rev);
  const has = (c: Cand) => c.caps.includes(cap);
  return {
    scan: old.scan,
    s1: hitFor(old.s1, has),
    s2: hitFor(old.s2, has),
    both: hitFor(old.both, has),
  };
}

function seamParent(dir: string): string | null {
  const shas = git(['log', '--diff-filter=A', '--format=%H', '--', `${dir}/`])
    .trim()
    .split('\n');
  const first = shas[shas.length - 1];
  if (!first) return null;
  try {
    return resolveRev(`${first}^`);
  } catch {
    return null;
  }
}

function controlCommand(): number {
  const h = head();
  const pre = controlHit(PRE_SEAM, FSNOTIFY);
  const importers = [...pre.scan.modules.values()]
    .filter((m) => m.caps.includes(FSNOTIFY))
    .map((m) => m.dir);
  const cards = renderCards(pre.scan, 'go', null);
  const visible = importers.filter((d) =>
    new RegExp(`## ${d} go[^#]*caps:[^\\n]*${FSNOTIFY}`).test(cards),
  );
  const headImporters = [...h.scan.modules.values()]
    .filter((m) => m.caps.includes(FSNOTIFY))
    .map((m) => m.dir);
  const headWatchers = importers.filter((d) => h.scan.modules.has(d));
  const guard = guardOf(h.scan, headWatchers, { caps: [FSNOTIFY], words: ['watch', 'files'] });
  const further = [
    { seam: 'internal/ids', family: 'id-gen', cap: 'crypto/rand' },
    { seam: 'internal/ipcerr', family: 'error-map', cap: null },
  ].map((f) => {
    const parent = seamParent(f.seam);
    if (!parent || !f.cap)
      return { ...f, parent, status: parent ? 'no capability signal' : 'parent unreachable' };
    const hit = controlHit(parent, f.cap);
    return { ...f, parent, status: hit.s1.found ? 'found' : 'missed', s1: hit.s1, s2: hit.s2 };
  });
  const reachable = further.filter((f) => f.status === 'found' || f.status === 'missed');
  const foundN = reachable.filter((f) => f.status === 'found').length;
  const headGuarded = Object.keys(s1(h.scan).seamOnly).includes(FSNOTIFY);
  const mapPass =
    pre.s1.found && headGuarded && (reachable.length === 0 || foundN * 2 >= reachable.length);
  const control = {
    preSeam: {
      rev: PRE_SEAM,
      importers,
      planNamed: WATCH_PACKAGES,
      note: 'gitsession mentions fsnotify only in comments; it imports no fsnotify',
      map: { s1: pre.s1, s2: pre.s2, both: pre.both },
      survey: {
        cardsListFsnotify: visible,
        agentRun: 'pending: unit S002 renders the old-tree cards; run only when S001 fresh < 200k',
      },
    },
    head: {
      fsnotifyImporters: headImporters,
      mapArm: headGuarded ? 'guarded: fsnotify imported only by its seam' : 'not guarded',
      consumers: headWatchers,
      surveyArm: guard.guarded
        ? `guarded: every consumer owns, adopts or imports an adopter of family ${guard.family}`
        : 'not guarded',
    },
    further,
    frontend: {
      reachable: false,
      reason: 'U42-U47 predate the history root 201eec0f4 (v0.2.12): stated, not counted',
    },
    barMap: mapPass ? 'pass' : 'fail',
    stage: 'map arm deterministic part; survey arm agent run pending',
  };
  const ledger = existsSync(LEDGER)
    ? readJson<Record<string, unknown>>(LEDGER)
    : { arms: {}, families: [] };
  writeJson(LEDGER, { ...ledger, control });
  const rank = (hit: ControlHit) => `${hit.rank ?? 'none'}${hit.found ? ' (top 12)' : ''}`;
  console.log(
    `control: pre-seam fsnotify importers ${importers.map(shortDir).join(', ')}; map arm S1 rank ${rank(pre.s1)}, S2 rank ${rank(pre.s2)}, union rank ${rank(pre.both)}`,
  );
  console.log(
    `control: HEAD fsnotify importers ${headImporters.join(', ')}; map arm ${control.head.mapArm}; survey classification ${control.head.surveyArm}`,
  );
  console.log(
    `control: further ${further.map((f) => `${f.seam} ${f.status}`).join('; ')}; map bar ${control.barMap}`,
  );
  return 0;
}

// Dossiers.

interface Needles {
  caps: RegExp[];
  syms: RegExp[];
  stems: Set<string>;
}

function needlesOf(c: Family): Needles {
  const last = (cap: string) => {
    const parts = cap.split('/');
    const seg = /^v\d+$/.test(parts[parts.length - 1])
      ? parts[parts.length - 2]
      : parts[parts.length - 1];
    return seg.replace(/[^\w]/g, '');
  };
  const syms = new Set<string>();
  const stems = new Set<string>();
  for (const s of c.signals) {
    for (const m of s.matchAll(/#(\w+)/g)) syms.add(m[1]);
    const st = /^s3 stem (\S+)/.exec(s)?.[1];
    if (st) stems.add(st);
  }
  return {
    caps: c.caps.map((x) => new RegExp(`\\b${last(x)}\\.`)),
    syms: [...syms].map((x) => new RegExp(`\\b${x}\\b`)),
    stems,
  };
}

function callersOf(calls: readonly Call[], dir: string): [string, number][] {
  const by = new Map<string, number>();
  for (const c of calls) if (c.to === dir) by.set(c.from, (by.get(c.from) ?? 0) + 1);
  return [...by].sort((a, b) => b[1] - a[1] || byCodepoint(a[0], b[0]));
}

function keyUnits(
  m: Module,
  need: Needles,
  rows: ReadonlyMap<string, Row>,
  texts: Map<string, string>,
  n: number,
): string[] {
  const out: { line: string; lines: number }[] = [];
  for (const f of m.files) {
    const text = texts.get(f) ?? '';
    for (const u of extractUnits(f, text)) {
      const row = rows.get(`${f}:${u.start}`);
      const stem = row?.label.split('.').slice(0, 2).join('.');
      const hit =
        (stem !== undefined && need.stems.has(stem)) ||
        need.caps.some((r) => r.test(u.body)) ||
        need.syms.some((r) => r.test(u.body));
      if (!hit) continue;
      const lines = u.end - u.start + 1;
      out.push({
        lines,
        line: `- ${f}:${u.start}-${u.end} ${u.name} (${lines} lines)${row ? `: ${row.desc}` : ''}`,
      });
    }
  }
  return out
    .sort((a, b) => b.lines - a.lines)
    .slice(0, n)
    .map((x) => x.line);
}

/** Dossier of a family: members with locations and sizes, callers by package, seam use, guard. */
export function dossierOf(f: Family, h: Head, rows: readonly Row[]): string {
  const need = needlesOf(f);
  const uses = usesOf(h.scan, h.calls);
  const byLoc = new Map(rows.map((r) => [`${r.file}:${r.line}`, r]));
  const members = f.packages
    .map((d) => h.scan.modules.get(d))
    .filter((m): m is Module => m !== undefined);
  const texts = new Map<string, string>();
  const src = treeSource(ROOT);
  for (const m of members) for (const [p, t] of src.read(m.files)) texts.set(p, t);
  const render1 = (perMember: number) => {
    const parts = members.map((m) => {
      const inFamily = [...(uses.get(m.dir) ?? [])]
        .filter(([d]) => f.packages.includes(d))
        .map(([d, n]) => `${shortDir(d)}(${n})`);
      const seams = [...(uses.get(m.dir) ?? [])]
        .filter(([d]) => (h.scan.modules.get(d)?.owns.length ?? 0) > 0)
        .map(([d]) => `${shortDir(d)} [${h.scan.modules.get(d)?.owns.join(',')}]`);
      const key = keyUnits(m, need, byLoc, texts, perMember);
      const callers = callersOf(h.calls ?? [], m.dir)
        .slice(0, 8)
        .map(([d, n]) => `${shortDir(d)}${f.packages.includes(d) ? '*' : ''}(${n})`);
      return [
        renderCard(m, uses.get(m.dir), true),
        `calls other members: ${inFamily.join(' ') || '-'}`,
        `calls modules that own a guarded seam: ${seams.join(' ') || '-'}`,
        `callers by module (* member): ${callers.join(' ') || '-'}`,
        'key units:',
        ...(key.length > 0 ? key : ['- none matched']),
      ].join('\n');
    });
    return parts.join('\n\n');
  };
  const guard = guardOf(h.scan, f.packages, { caps: f.caps, words: f.words });
  const headText = [
    `# Family ${f.id} (${f.lang}, ${f.packages.length} modules)`,
    `Found by: ${f.arms.join(', ')}. Evidence: ${f.signals.slice(0, 6).join('; ') || '-'}.`,
    `Guard at HEAD: ${guard.guarded ? `every member owns or adopts family ${guard.family}` : 'no family guards every member'}.`,
    '',
    '## Members',
    '',
  ].join('\n');
  for (let n = KEY_UNITS; n >= 1; n--) {
    const text = `${headText}${render1(n)}\n`;
    if (Buffer.byteLength(text) <= DOSSIER_BYTES || n === 1) return text;
  }
  return headText;
}

function dossierCommand(id: string): number {
  const f = readPool().find((x) => x.id === id);
  if (!f) {
    console.error(`dossier: no family ${id} in ${POOL}`);
    return 2;
  }
  process.stdout.write(dossierOf(f, head(), readIndex(defaultDir()).index.rows));
  return 0;
}

// Cards.

function cardsCommand(o: { rev?: string; tree?: string; lang?: string; out?: string }): number {
  const src = o.rev ? revSource(o.rev) : treeSource(resolve(o.tree ?? ROOT));
  const scan = scanSource(src);
  const h = !o.rev && !o.tree ? loadCalls(scan, ROOT) : null;
  const langs = o.lang ? [o.lang as 'go' | 'ts'] : (['go', 'ts'] as const);
  const text = langs
    .map(
      (l) => `# ${l === 'go' ? 'Go packages' : 'Frontend modules'}\n\n${renderCards(scan, l, h)}`,
    )
    .join('\n\n');
  if (o.out) writeText(resolve(o.out), `${text}\n`);
  const n = (l: string) => [...scan.modules.values()].filter((m) => m.lang === l).length;
  console.log(
    `cards: ${n('go')} go packages, ${n('ts')} frontend modules, ${Buffer.byteLength(text)} bytes${o.out ? ` -> ${o.out}` : ''}`,
  );
  if (!o.out) console.log(text);
  return 0;
}

// Units: plan, next, check, ingest, status.

function seedFamilies(h: Head): Family[] {
  if (!existsSync(SEEDS)) return [];
  return readJson<Seed[]>(SEEDS).map((s) => {
    const missing = s.packages.filter((p) => !h.scan.modules.has(p));
    if (missing.length > 0) throw new Error(`seed ${s.id}: no module ${missing.join(', ')}`);
    const lines = s.packages.reduce(
      (a, d) => a + Math.min(2000, h.scan.modules.get(d)?.lines ?? 0),
      0,
    );
    return {
      id: `M-${sha8([s.lang, ...[...s.packages].sort(byCodepoint)])}`,
      lang: s.lang,
      packages: [...s.packages].sort(byCodepoint),
      arms: ['seed'],
      signals: [],
      caps: [],
      words: [],
      rank: lines * s.packages.length,
    };
  });
}

interface SurveyFamily {
  family: string;
  feature: string;
  lang: 'go' | 'ts';
  members: { module: string; how: string }[];
  owner: string;
  evidence: string;
}

/** Survey families the unit ingested, as pool entries. */
function surveyFamilies(h: Head): Family[] {
  if (!existsSync(SURVEY_OUT)) return [];
  const out: Family[] = [];
  const file = join(SURVEY_OUT, 'S001.jsonl');
  if (!existsSync(file)) return out;
  for (const l of readFileSync(file, 'utf8').split('\n').filter(Boolean)) {
    const e = tryJson(l) as Partial<SurveyFamily> | undefined;
    if (!e?.family || !e.members) continue;
    const packages = e.members
      .filter((m) => m.how === 'owns')
      .map((m) => m.module)
      .sort(byCodepoint);
    if (packages.length < 2) continue;
    const lines = packages.reduce(
      (a, d) => a + Math.min(2000, h.scan.modules.get(d)?.lines ?? 0),
      0,
    );
    out.push({
      id: `V-${sha8([e.lang ?? 'go', ...packages])}`,
      lang: e.lang ?? 'go',
      packages,
      arms: ['survey'],
      signals: [`survey ${e.feature ?? e.family}`],
      caps: [],
      words: splitWords(`${e.feature ?? ''} ${e.family}`),
      rank: lines * packages.length,
    });
  }
  return out;
}

/** Union by member-set Jaccard >= 0.5; arms and signals of merged entries join. */
function unite(lists: readonly Family[][]): Family[] {
  const out: Family[] = [];
  for (const f of lists.flat().sort((a, b) => b.rank - a.rank)) {
    const hit = out.find((x) => x.lang === f.lang && jaccard(x.packages, f.packages) >= 0.5);
    if (!hit) {
      out.push({ ...f, arms: [...f.arms] });
      continue;
    }
    hit.arms = [...new Set([...hit.arms, ...f.arms])];
    hit.signals = [...new Set([...hit.signals, ...f.signals])];
    hit.caps = [...new Set([...hit.caps, ...f.caps])];
    hit.words = [...new Set([...hit.words, ...f.words])];
  }
  return out;
}

function planCommand(): number {
  const h = head();
  const map = existsSync(MAP) ? readJson<MapFile>(MAP) : null;
  if (!map) {
    console.error('plan: run dup:features --candidates first');
    return 2;
  }
  const fromMap: Family[] = map.candidates.slice(0, TOP).map((c) => ({ ...c, arms: ['map'] }));
  // Judge order: found by two arms, then curated seeds, then map rank.
  const tier = (f: Family) => (f.arms.length > 1 ? 0 : f.arms[0] === 'seed' ? 1 : 2);
  const pool = unite([fromMap, seedFamilies(h), surveyFamilies(h)]).sort(
    (a, b) => tier(a) - tier(b) || b.rank - a.rank,
  );
  const old = readUnits();
  const units = old.filter((u) => u.kind === 'survey' || pool.some((f) => f.id === u.family));
  const surveyUnit = (unit: string, rev?: string): FeatUnit => {
    const scan = rev ? scanSource(revSource(rev)) : h.scan;
    return {
      unit,
      kind: 'survey',
      cards: [...scan.modules.keys()].sort(byCodepoint),
      files: [],
      ...(rev ? { rev } : {}),
    };
  };
  if (!units.some((u) => u.unit === 'S001')) units.unshift(surveyUnit('S001'));
  if (!units.some((u) => u.unit === 'S002')) units.splice(1, 0, surveyUnit('S002', PRE_SEAM));
  let n = units.filter((u) => u.kind === 'feature').length;
  for (const f of pool.filter((x) => !units.some((u) => u.family === x.id)))
    units.push({
      unit: `D${String(++n).padStart(3, '0')}`,
      kind: 'feature',
      cards: [f.id],
      files: [],
      family: f.id,
    });
  writeJson(POOL, pool);
  writeJson(UNITS, units);
  console.log(`plan: ${units.length} units, ${pool.length} families`);
  for (const u of units)
    console.log(
      `  ${u.unit} ${u.kind} ${u.family ? `${u.family} ${pool.find((f) => f.id === u.family)?.arms.join('+')}` : (u.rev ?? 'HEAD')}`,
    );
  return 0;
}

interface Rendered {
  unit: string;
  kind: string;
  model: string;
  prompt: string;
  out: string;
  hardStop: number;
}

function renderSurvey(u: FeatUnit): Rendered {
  const d = unitDir(u.unit);
  const cardsPath = join(d, 'cards.md');
  const out = join(d, 'out.jsonl');
  const prompt = join(d, 'prompt.md');
  const src = u.rev ? revSource(u.rev) : treeSource(ROOT);
  const scan = scanSource(src);
  const calls = u.rev ? null : loadCalls(scan, ROOT);
  const text = (['go', 'ts'] as const)
    .map(
      (l) =>
        `# ${l === 'go' ? 'Go packages' : 'Frontend modules'}\n\n${renderCards(scan, l, calls)}`,
    )
    .join('\n\n');
  writeText(cardsPath, `${text}\n`);
  writeText(
    prompt,
    render(promptTemplate('survey.md'), {
      unit: u.unit,
      projectPath: ROOT,
      cardsPath,
      outPath: out,
      treeNote: u.rev
        ? `The cards describe the tree at git revision ${u.rev}, not the current tree. Verify with \`git show ${u.rev}:<path>\`; \`codegraph_explore\` reads the current tree only (call it once with projectPath ${ROOT}, then use git).`
        : `The cards describe the current tree in ${ROOT}.`,
    }),
  );
  return { unit: u.unit, kind: u.kind, model: MODEL, prompt, out, hardStop: HARD_STOP };
}

function renderJudge(u: FeatUnit): Rendered {
  const f = readPool().find((x) => x.id === u.family);
  if (!f) throw new Error(`family ${u.family} of ${u.unit} is not in ${POOL}`);
  const d = unitDir(u.unit);
  const cardsPath = join(d, 'dossier.md');
  const out = join(d, 'out.jsonl');
  const prompt = join(d, 'prompt.md');
  writeText(cardsPath, dossierOf(f, head(), readIndex(defaultDir()).index.rows));
  writeText(
    prompt,
    render(promptTemplate('feature-judge.md'), {
      unit: u.unit,
      family: f.id,
      projectPath: ROOT,
      cardsPath,
      outPath: out,
    }),
  );
  return { unit: u.unit, kind: u.kind, model: MODEL, prompt, out, hardStop: HARD_STOP };
}

function nextCommand(only?: string): number {
  const units = readUnits();
  const spend = readSpend();
  const budget = readBudget();
  const sums = sumFresh(spend, chapterName());
  const unit = pickUnit(pendingUnits(units, spend) as FeatUnit[], only);
  if (typeof unit === 'number') return unit;
  const kindCap = budget.kinds[unit.kind];
  const kindSum = sums.kinds.get(unit.kind) ?? 0;
  if (sums.total >= budget.total || (kindCap !== undefined && kindSum >= kindCap)) {
    console.error(
      `next: spend cap reached: total ${sums.total}/${budget.total}, ${unit.kind} ${kindSum}/${kindCap ?? '-'}`,
    );
    return 3;
  }
  const flying = existsSync(join(unitDir(unit.unit), 'prompt.md'));
  if (!flying) {
    if (unit.unit === 'S002') {
      const main = spend.find((s) => s.unit === 'S001' && !s.discarded);
      if (!main || main.fresh >= CONTROL_SURVEY_MAX) {
        console.error(
          `next: S002 (survey control) runs only after S001 and only when S001 fresh < ${CONTROL_SURVEY_MAX}; skip it and state so`,
        );
        return 3;
      }
    }
    const kept = spend.filter((s) => !s.discarded && s.kind === unit.kind);
    const projected =
      kept.length > 0
        ? Math.round(kept.reduce((a, s) => a + s.fresh, 0) / kept.length)
        : PROJECTION[unit.kind];
    console.error(
      `next: projected ${projected} fresh, after it ${sums.total + projected}/${budget.total}; hard stop ${HARD_STOP}`,
    );
    if (
      sums.total + projected > budget.total ||
      (kindCap !== undefined && kindSum + projected > kindCap)
    ) {
      console.error(`next: ${unit.unit} would pass a cap`);
      return 3;
    }
  }
  const r: Rendered = flying
    ? {
        unit: unit.unit,
        kind: unit.kind,
        model: MODEL,
        prompt: join(unitDir(unit.unit), 'prompt.md'),
        out: join(unitDir(unit.unit), 'out.jsonl'),
        hardStop: HARD_STOP,
      }
    : unit.kind === 'survey'
      ? renderSurvey(unit)
      : renderJudge(unit);
  console.log(JSON.stringify(r));
  return 0;
}

const jsonLines = (text: string): Record<string, unknown>[] =>
  text
    .split('\n')
    .filter((l) => l.trim() !== '')
    .map((l) => (tryJson(l) ?? { _bad: l.slice(0, 60) }) as Record<string, unknown>);

const FILE_LINE = /^[\w@./-]+:\d+(?:-\d+)?$/;
const ENUM = { verdict: ['feature-dup', 'partial', 'not-dup'], risk: ['low', 'med', 'high'] };

function surveyFamilyProblems(
  e: Record<string, unknown>,
  at: string,
  modules: ReadonlyMap<string, string>,
): string[] {
  const problems: string[] = [];
  const members = Array.isArray(e.members)
    ? (e.members as { module?: string; how?: string }[])
    : [];
  const langs = new Set(members.map((m) => modules.get(m.module ?? '')));
  for (const m of members)
    if (!modules.has(m.module ?? '') || !['owns', 'calls'].includes(m.how ?? ''))
      problems.push(`${at}: bad member ${JSON.stringify(m)}`);
  if (members.filter((m) => m.how === 'owns').length < 2)
    problems.push(`${at}: needs 2 or more members that own the logic`);
  if (langs.size !== 1 || !langs.has(e.lang as string))
    problems.push(`${at}: lang must match every member`);
  if (typeof e.owner !== 'string' || !modules.has(e.owner))
    problems.push(`${at}: owner is no module`);
  if (typeof e.feature !== 'string' || typeof e.evidence !== 'string' || e.evidence === '')
    problems.push(`${at}: feature and evidence are required`);
  return problems;
}

/** Problems of a survey output against the modules the cards listed. */
export function surveyProblems(text: string, modules: ReadonlyMap<string, string>): string[] {
  const problems: string[] = [];
  const seen = new Set<string>();
  let families = 0;
  for (const [i, e] of jsonLines(text).entries()) {
    const at = `line ${i + 1}`;
    if ('_bad' in e) problems.push(`${at}: not JSON`);
    else if (typeof e.module === 'string') {
      if (!modules.has(e.module)) problems.push(`${at}: unknown module ${e.module}`);
      else if (seen.has(e.module)) problems.push(`${at}: module ${e.module} twice`);
      seen.add(e.module);
      if (!Array.isArray(e.features) || e.features.some((x) => typeof x !== 'string' || x === ''))
        problems.push(`${at}: features must be non-empty strings`);
    } else if (typeof e.family === 'string') {
      families += 1;
      problems.push(...surveyFamilyProblems(e, at, modules));
    } else problems.push(`${at}: neither module nor family line`);
  }
  for (const m of modules.keys()) if (!seen.has(m)) problems.push(`module ${m} missing`);
  if (families === 0) problems.push('no family line');
  return problems;
}

function judgeMemberProblems(members: Record<string, unknown>[], family: Family): string[] {
  const problems: string[] = [];
  for (const m of members) {
    if (!family.packages.includes(m.package as string))
      problems.push(`member ${m.package} not in the dossier`);
    if (typeof m.file !== 'string' || !Number.isInteger(m.line) || !Number.isInteger(m.lines))
      problems.push(`member ${m.package}: file, line and lines are required`);
    if (typeof m.callsSeam !== 'boolean')
      problems.push(`member ${m.package}: callsSeam must be boolean`);
  }
  return problems;
}

function judgeFixProblems(e: Record<string, unknown>, members: unknown[]): string[] {
  const problems: string[] = [];
  const migrate = Array.isArray(e.migrate) ? (e.migrate as string[]) : [];
  if (e.verdict === 'not-dup') {
    if (e.net !== 0 || migrate.length > 0) problems.push('not-dup carries net 0 and no migrate');
    return problems;
  }
  if (members.length < 2) problems.push('2 or more members required');
  const seam = e.seam as { module?: unknown; offer?: unknown } | undefined;
  if (typeof seam?.module !== 'string' || typeof seam?.offer !== 'string')
    problems.push('seam.module and seam.offer required');
  if (migrate.length === 0 || migrate.some((x) => !FILE_LINE.test(x)))
    problems.push('migrate: file:line entries required');
  return problems;
}

/** Problems of a judge output line against the dossier's members. */
export function judgeProblems(text: string, family: Family): string[] {
  const rows = jsonLines(text);
  if (rows.length !== 1) return [`expected exactly 1 line, got ${rows.length}`];
  const e = rows[0];
  if ('_bad' in e) return ['not JSON'];
  const problems: string[] = [];
  if (e.family !== family.id) problems.push(`family must be ${family.id}`);
  if (!ENUM.verdict.includes(e.verdict as string))
    problems.push('verdict not in feature-dup|partial|not-dup');
  if (!ENUM.risk.includes(e.risk as string)) problems.push('risk not in low|med|high');
  if (!Number.isInteger(e.net)) problems.push('net must be an integer');
  const members = Array.isArray(e.members) ? (e.members as Record<string, unknown>[]) : [];
  problems.push(...judgeMemberProblems(members, family), ...judgeFixProblems(e, members));
  if (typeof e.bugRisk !== 'string' || typeof e.reason !== 'string' || e.reason === '')
    problems.push('bugRisk and reason are required');
  return problems;
}

function modulesOf(u: FeatUnit): Map<string, string> {
  return new Map(
    [...scanSource(u.rev ? revSource(u.rev) : treeSource(ROOT)).modules].map(([d, m]) => [
      d,
      m.lang,
    ]),
  );
}

function outputProblems(u: FeatUnit, text: string): string[] {
  if (u.kind === 'survey') return surveyProblems(text, modulesOf(u));
  const f = readPool().find((x) => x.id === u.family);
  return f ? judgeProblems(text, f) : [`no family ${u.family}`];
}

function checkCommand(unit: string): number {
  const u = readUnits().find((x) => x.unit === unit);
  const out = join(unitDir(unit), 'out.jsonl');
  if (!u || !existsSync(out)) {
    console.error(`check: no unit ${unit} or no ${out}`);
    return 2;
  }
  const problems = outputProblems(u, readFileSync(out, 'utf8'));
  for (const p of problems.slice(0, 30)) console.error(`check: ${p}`);
  if (problems.length > 0) return 1;
  console.log(`check: ${unit} ok`);
  return 0;
}

/** Other units' dossiers and the cards of the other survey are answer keys. */
const otherUnitLeak = (text: string, unit: string): string[] =>
  [...text.matchAll(/index-runs\/([SD]\d{3})\b/g)]
    .map((m) => m[1])
    .filter((x) => x !== unit)
    .map((x) => `leak: touched unit ${x}`);

interface Ledger {
  control?: Record<string, unknown>;
  arms: Record<string, unknown>;
  families: Record<string, unknown>[];
  spend?: Record<string, number>;
}

function writeLedger(patch: (l: Ledger) => void): void {
  const l = existsSync(LEDGER) ? readJson<Ledger>(LEDGER) : { arms: {}, families: [] };
  l.arms ??= {};
  l.families ??= [];
  patch(l);
  const sums = sumFresh(readSpend(), chapterName());
  l.spend = {
    total: sums.total,
    survey: sums.kinds.get('survey') ?? 0,
    feature: sums.kinds.get('feature') ?? 0,
  };
  writeJson(LEDGER, l);
}

function ingestSurvey(u: FeatUnit, entries: Record<string, unknown>[], fresh: number): void {
  const h = head();
  const fams = entries.filter((e) => typeof e.family === 'string') as unknown as SurveyFamily[];
  writeText(
    join(SURVEY_OUT, `${u.unit}.jsonl`),
    `${entries.map((e) => JSON.stringify(e)).join('\n')}\n`,
  );
  if (u.rev) {
    const watchers = new Set(WATCH_PACKAGES);
    const found = fams.filter((f) => f.members.filter((m) => watchers.has(m.module)).length >= 3);
    writeLedger((l) => {
      l.control = {
        ...l.control,
        survey: {
          unit: u.unit,
          fresh,
          found: found.length > 0,
          families: found.map((f) => f.family),
        },
      };
    });
    console.log(
      `ingest: control survey ${found.length > 0 ? 'rediscovered' : 'missed'} file watching`,
    );
    return;
  }
  const scored = fams.map((f) => {
    const owns = f.members.filter((m) => m.how === 'owns').map((m) => m.module);
    const g = guardOf(h.scan, owns, { caps: [], words: splitWords(`${f.feature} ${f.family}`) });
    return {
      id: `V-${sha8([f.lang, ...[...owns].sort(byCodepoint)])}`,
      family: f.family,
      lang: f.lang,
      owner: f.owner,
      members: owns,
      guarded: g.guarded,
      guardFamily: g.family ?? null,
    };
  });
  writeLedger((l) => {
    l.arms.survey = { unit: u.unit, fresh, families: scored };
  });
  console.log(
    `ingest: ${fams.length} survey families, ${scored.filter((s) => s.guarded).length} guarded; run dup:features --plan to add judge units`,
  );
}

function ingestJudge(u: FeatUnit, e: Record<string, unknown>, agent: string, fresh: number): void {
  const f = readPool().find((x) => x.id === u.family) as Family;
  writeText(join(VERDICTS, `${u.unit}.jsonl`), `${JSON.stringify(e)}\n`);
  const row = {
    id: f.id,
    unit: u.unit,
    lang: f.lang,
    members: e.members,
    seam: e.seam ?? null,
    migrate: e.migrate ?? [],
    net: e.net,
    risk: e.risk,
    bugRisk: e.bugRisk,
    verdict: e.verdict,
    arms: f.arms,
    judge: { agent, fresh },
  };
  writeLedger((l) => {
    l.families = [...l.families.filter((x) => x.id !== f.id), row];
  });
  console.log(`ingest: ${f.id} ${e.verdict} net ${e.net} risk ${e.risk}`);
}

function ingestCommand(unit: string, transcript: string): number {
  const units = readUnits();
  const run = openIngest(units, unit, transcript);
  if (typeof run === 'number') return run;
  const { u, d, text, usage, line } = run;
  const out = join(d, 'out.jsonl');
  const problems = [
    ...auditTranscript(text, out, ROOT, u.kind),
    ...otherUnitLeak(text, unit),
    ...(usage.fresh > HARD_STOP ? [`fresh ${usage.fresh} passed the hard stop ${HARD_STOP}`] : []),
    ...(existsSync(out) ? outputProblems(u, readFileSync(out, 'utf8')) : ['no output file']),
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
  const entries = jsonLines(readFileSync(out, 'utf8'));
  appendFileSync(SPEND, `${JSON.stringify(line)}\n`);
  if (u.kind === 'survey') ingestSurvey(u, entries, usage.fresh);
  else ingestJudge(u, entries[0], line.agent, usage.fresh);
  console.log(`ingest: ${unit} ${usage.fresh} fresh, ${usage.total} total, ${usage.steps} steps`);
  console.log(
    'git add scripts/dedup/testdata/features scripts/dedup/testdata/features.json scripts/dedup/testdata/spend',
  );
  console.log(`subject: chore(dedup): feature ${u.kind === 'survey' ? 'survey' : 'judge'} ${unit}`);
  return 0;
}

function statusCommand(): number {
  const units = readUnits();
  const spend = readSpend();
  const budget = readBudget();
  const sums = sumFresh(spend, chapterName());
  const pending = pendingUnits(units, spend);
  console.log(
    `status: ${units.length - pending.length} of ${units.length} units done; fresh ${sums.total}/${budget.total}; survey ${sums.kinds.get('survey') ?? 0}/${budget.kinds.survey ?? '-'}, feature ${sums.kinds.get('feature') ?? 0}/${budget.kinds.feature ?? '-'}`,
  );
  for (const u of pending)
    console.log(
      `  pending ${u.unit} ${u.kind}${(u as FeatUnit).family ? ` ${(u as FeatUnit).family}` : ''}`,
    );
  const l = existsSync(LEDGER) ? readJson<Ledger>(LEDGER) : null;
  for (const f of l?.families ?? [])
    console.log(
      `  ${f.id} ${f.verdict} net ${f.net} risk ${f.risk} arms ${(f.arms as string[]).join('+')}`,
    );
  return 0;
}

function main(): number {
  const { values: o } = parseArgs({
    options: {
      cards: { type: 'boolean', default: false },
      rev: { type: 'string' },
      tree: { type: 'string' },
      lang: { type: 'string' },
      out: { type: 'string' },
      candidates: { type: 'boolean', default: false },
      cut: { type: 'string' },
      control: { type: 'boolean', default: false },
      plan: { type: 'boolean', default: false },
      dossier: { type: 'string' },
      next: { type: 'boolean', default: false },
      unit: { type: 'string' },
      check: { type: 'string' },
      ingest: { type: 'string' },
      agent: { type: 'string' },
      transcript: { type: 'string' },
      status: { type: 'boolean', default: false },
    },
  });
  try {
    if (o.cards) return cardsCommand(o);
    if (o.candidates) return candidatesCommand(o.cut ? Number(o.cut) : DEFAULT_CUT);
    if (o.control) return controlCommand();
    if (o.plan) return planCommand();
    if (o.dossier) return dossierCommand(o.dossier);
    if (o.next) return nextCommand(o.unit);
    if (o.check) return checkCommand(o.check);
    if (o.ingest) {
      const file = transcriptOf(o);
      return file ? ingestCommand(o.ingest, file) : 2;
    }
    if (o.status) return statusCommand();
  } catch (e) {
    console.error(`features: ${(e as Error).message}`);
    return 2;
  }
  console.error(
    'usage: dup:features --cards [--rev|--tree] [--lang] [--out] | --candidates [--cut] | --control | --plan | --dossier <id> | --next [--unit] | --check <unit> | --ingest <unit> (--agent <id> | --transcript <file>) | --status',
  );
  return 2;
}

if (import.meta.main) process.exit(main());
