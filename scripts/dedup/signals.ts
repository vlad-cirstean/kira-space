#!/usr/bin/env bun
/**
 * Deterministic duplication and dead-code signals, one file per source.
 *   bun scripts/dedup/signals.ts [--tree <base>] [--db <codegraph.db>] [--source <name>...]
 * Sources: jscpd, dupl, codegraph, families, knip, deadcode, uiaudit. The tree holds the sources
 * and its own node_modules (default: this checkout); output goes to this checkout's
 * testdata/signals/<source>.jsonl, one `SignalRecord` per line. Scope: prod and test files of
 * testdata/files.json.
 */
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, relative, resolve } from 'node:path';
import { parseArgs } from 'node:util';
import { dataPath, JSCPD_MIN_LINES, JSCPD_MIN_TOKENS, ROOT, readJson, runCmd } from './config';
import { extractUnits, FAMILIES, matchFamilies } from './families';
import type { FileEntry } from './files';
import type { SignalMember, SignalRecord } from './schema';

const DUPL_SIGNAL_THRESHOLD = 60;
const SOURCES = ['jscpd', 'dupl', 'codegraph', 'families', 'knip', 'deadcode', 'uiaudit'] as const;
type Source = (typeof SOURCES)[number];

type Scope = Map<string, 'prod' | 'test'>;

function loadScope(): Scope {
  const files = readJson<{ files: FileEntry[] }>(dataPath(ROOT, 'files.json')).files;
  const scope: Scope = new Map();
  for (const f of files) if (f.class === 'prod' || f.class === 'test') scope.set(f.path, f.class);
  return scope;
}

const byLines = (a: SignalRecord, b: SignalRecord) => b.lines - a.lines;

/** Keeps in-scope members, tagged with their class; null when fewer than `min` remain. */
function scoped(
  members: readonly SignalMember[],
  scope: Scope,
  min: number,
): SignalMember[] | null {
  const kept: SignalMember[] = [];
  for (const m of members) {
    const cls = scope.get(m.file);
    if (cls) kept.push({ ...m, class: cls });
  }
  return kept.length >= min ? kept : null;
}

function pairRecord(
  source: string,
  index: number,
  a: SignalMember,
  b: SignalMember,
  score: number,
  scope: Scope,
): SignalRecord | null {
  const members = scoped([a, b], scope, 2);
  if (!members) return null;
  const lines = Math.max(...members.map((m) => m.end - m.start + 1));
  return { source, group: `${source}-${index}`, members, score, lines };
}

interface JscpdSide {
  name: string;
  start: number;
  end: number;
}

export function jscpdRecords(
  report: { duplicates: { tokens: number; firstFile: JscpdSide; secondFile: JscpdSide }[] },
  toPath: (name: string) => string,
  scope: Scope,
  offset: number,
): SignalRecord[] {
  const out: SignalRecord[] = [];
  for (const [i, d] of report.duplicates.entries()) {
    const side = (s: JscpdSide) => ({ file: toPath(s.name), start: s.start, end: s.end });
    const r = pairRecord(
      'jscpd',
      offset + i,
      side(d.firstFile),
      side(d.secondFile),
      d.tokens,
      scope,
    );
    if (r) out.push(r);
  }
  return out;
}

const DUPL_LINE = /^(.+?):(\d+)-(\d+): duplicate of (.+?):(\d+)-(\d+)$/;

export function duplRecords(text: string, scope: Scope, offset: number): SignalRecord[] {
  const out: SignalRecord[] = [];
  for (const line of text.split('\n')) {
    const m = DUPL_LINE.exec(line);
    if (!m) continue;
    const a = { file: m[1], start: Number(m[2]), end: Number(m[3]) };
    const b = { file: m[4], start: Number(m[5]), end: Number(m[6]) };
    const r = pairRecord('dupl', offset + out.length, a, b, a.end - a.start + 1, scope);
    if (r) out.push(r);
  }
  return out;
}

function toolBin(tree: string, name: string): string {
  const own = join(tree, 'node_modules', '.bin', name);
  return existsSync(own) ? own : join(ROOT, 'node_modules', '.bin', name);
}

async function jscpdSignals(tree: string, scope: Scope): Promise<SignalRecord[]> {
  const out: SignalRecord[] = [];
  for (const cls of ['prod', 'test'] as const) {
    const files = [...scope].filter(
      ([f, c]) => c === cls && /\.(?:ts|mts|mjs|js|vue|astro|css)$/.test(f),
    );
    const dir = mkdtempSync(join(tmpdir(), 'jscpd-'));
    try {
      writeFileSync(join(dir, 'config.json'), '{}');
      await runCmd(
        [
          toolBin(tree, 'jscpd'),
          '-c',
          join(dir, 'config.json'),
          '--format',
          'typescript,javascript,vue,astro,css',
          '--min-tokens',
          String(JSCPD_MIN_TOKENS),
          '--min-lines',
          String(JSCPD_MIN_LINES),
          '--reporters',
          'json',
          '--output',
          dir,
          '--absolute',
          '--silent',
          ...files.map(([f]) => f),
        ],
        tree,
      );
      const report = readJson<Parameters<typeof jscpdRecords>[0]>(join(dir, 'jscpd-report.json'));
      out.push(...jscpdRecords(report, (n) => relative(tree, n), scope, out.length));
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  }
  return out.sort(byLines);
}

async function duplSignals(tree: string, scope: Scope): Promise<SignalRecord[]> {
  const out: SignalRecord[] = [];
  for (const cls of ['prod', 'test'] as const) {
    const files = [...scope.keys()].filter((f) => scope.get(f) === cls && f.endsWith('.go'));
    const text = await runCmd(
      [
        'go',
        'tool',
        ...modfileFlag(tree),
        'dupl',
        '-files',
        '-plumbing',
        '-t',
        String(DUPL_SIGNAL_THRESHOLD),
      ],
      tree,
      { input: files.join('\n') },
    );
    out.push(...duplRecords(text, scope, out.length));
  }
  return out.sort(byLines);
}

/** A base worktree predates the `tool` lines of go.mod; borrow this checkout's. */
function modfileFlag(tree: string): string[] {
  return resolve(tree) === ROOT ? [] : [`-modfile=${join(ROOT, 'go.mod')}`];
}

interface CodegraphGroup {
  sweep: string;
  score: number;
  lines: number;
  members: { name: string; loc: string }[];
}

export function codegraphRecords(groups: readonly CodegraphGroup[], scope: Scope): SignalRecord[] {
  const out: SignalRecord[] = [];
  const counts = new Map<string, number>();
  for (const g of groups) {
    const members = scoped(
      g.members.map((m) => {
        const hit = /^(.+):(\d+)-(\d+)$/.exec(m.loc);
        return {
          file: hit?.[1] ?? m.loc,
          start: Number(hit?.[2]),
          end: Number(hit?.[3]),
          symbol: m.name,
        };
      }),
      scope,
      2,
    );
    if (!members) continue;
    const n = counts.get(g.sweep) ?? 0;
    counts.set(g.sweep, n + 1);
    out.push({
      source: `codegraph:${g.sweep}`,
      group: `codegraph-${g.sweep}-${n}`,
      members,
      score: g.score,
      lines: g.lines,
    });
  }
  return out.sort(byLines);
}

async function codegraphSignals(
  tree: string,
  scope: Scope,
  db: string | undefined,
): Promise<SignalRecord[]> {
  const cmd = [
    'bun',
    join(ROOT, 'scripts', 'codegraph-duplicates.ts'),
    '--json',
    '--include-tests',
    '--top',
    '100000',
    '--root',
    tree,
  ];
  if (db) cmd.push('--db', resolve(db));
  const text = await runCmd(cmd, tree);
  const report = JSON.parse(text) as { groups: CodegraphGroup[] };
  return codegraphRecords(report.groups, scope);
}

function familySignals(tree: string, scope: Scope): SignalRecord[] {
  const matches = [];
  for (const [file] of scope) {
    if (!/\.(?:go|ts|mts|mjs|js|vue)$/.test(file)) continue;
    matches.push(...matchFamilies(extractUnits(file, readFileSync(join(tree, file), 'utf8'))));
  }
  const out: SignalRecord[] = [];
  for (const f of FAMILIES) {
    const mine = matches.filter((m) => m.family === f.id);
    const members = mine.map((m) => ({
      file: m.unit.file,
      start: m.unit.start,
      end: m.unit.end,
      symbol: m.unit.name,
      class: scope.get(m.unit.file) as 'prod' | 'test',
      handRolled: m.handRolled,
    }));
    if (members.length === 0) continue;
    const lib = [f.lib?.go, f.lib?.ts].filter(Boolean).map((r) => r?.source);
    out.push({
      source: 'families',
      group: f.id,
      members,
      score: members.filter((m) => m.handRolled).length,
      lines: members.reduce((a, m) => a + m.end - m.start + 1, 0),
      ...(lib.length > 0 ? { lib: lib.join(' | ') } : {}),
    });
  }
  return out;
}

interface KnipIssue {
  file: string;
  files?: { name: string }[];
  exports?: { name: string; line: number }[];
  types?: { name: string; line: number }[];
}

export function knipMembers(report: { issues: KnipIssue[] }): Map<string, SignalMember> {
  const out = new Map<string, SignalMember>();
  for (const i of report.issues) {
    for (const f of i.files ?? []) out.set(f.name, { file: f.name, start: 1, end: 1 });
    for (const e of [...(i.exports ?? []), ...(i.types ?? [])]) {
      out.set(`${i.file}#${e.name}`, { file: i.file, start: e.line, end: e.line, symbol: e.name });
    }
  }
  return out;
}

async function knipRun(tree: string, args: string[]): Promise<{ issues: KnipIssue[] }> {
  const text = await runCmd([toolBin(tree, 'knip'), ...args, '--reporter', 'json'], tree, {
    okCodes: [1],
  });
  return JSON.parse(text) as { issues: KnipIssue[] };
}

async function knipSignals(tree: string, scope: Scope): Promise<SignalRecord[]> {
  const production = knipMembers(await knipRun(tree, ['--production']));
  const everything = knipMembers(await knipRun(tree, []));
  const out: SignalRecord[] = [];
  for (const [key, m] of new Map([...production, ...everything])) {
    const members = scoped([m], scope, 1);
    if (!members) continue;
    out.push({
      source: 'knip',
      group: `knip-${out.length}`,
      members,
      score: 1,
      lines: 1,
      testOnly: !everything.has(key),
      tool: 'knip',
    });
  }
  return out;
}

interface DeadcodePackage {
  Funcs: { Name: string; Position: { File: string; Line: number }; Generated: boolean }[];
}

export function deadcodeFuncs(
  packages: readonly DeadcodePackage[],
): Map<string, { file: string; line: number; name: string }> {
  const out = new Map<string, { file: string; line: number; name: string }>();
  for (const p of packages) {
    for (const f of p.Funcs) {
      if (f.Generated) continue;
      out.set(`${f.Position.File}:${f.Position.Line}`, {
        file: f.Position.File,
        line: f.Position.Line,
        name: f.Name,
      });
    }
  }
  return out;
}

async function deadcodeRun(tree: string, test: boolean) {
  const text = await runCmd(
    ['go', 'tool', ...modfileFlag(tree), 'deadcode', ...(test ? ['-test'] : []), '-json', './...'],
    tree,
  );
  return deadcodeFuncs(JSON.parse(text || '[]') as DeadcodePackage[]);
}

function deadcodeSignals(
  tree: string,
  scope: Scope,
  prod: ReturnType<typeof deadcodeFuncs>,
  withTests: ReturnType<typeof deadcodeFuncs>,
): SignalRecord[] {
  const darwinDirs = new Set(
    [...scope.keys()].filter((f) => f.endsWith('_darwin.go')).map((f) => dirname(f)),
  );
  const out: SignalRecord[] = [];
  for (const [key, f] of prod) {
    if (!scope.has(f.file)) continue;
    const text = readFileSync(join(tree, f.file), 'utf8');
    const unit = extractUnits(f.file, text).find((u) => u.start === f.line);
    const end = unit?.end ?? f.line;
    const members = scoped([{ file: f.file, start: f.line, end, symbol: f.name }], scope, 1);
    if (!members) continue;
    out.push({
      source: 'deadcode',
      group: `deadcode-${out.length}`,
      members,
      score: 1,
      lines: end - f.line + 1,
      testOnly: !withTests.has(key),
      platformRisk: darwinDirs.has(dirname(f.file)),
      tool: 'deadcode',
    });
  }
  return out.sort(byLines);
}

interface UiauditRaw {
  results: {
    id: string;
    clusters: { key: string; size: number; sites: { file: string; line: number }[] }[];
  }[];
}

export function uiauditRecords(raw: UiauditRaw, scope: Scope): SignalRecord[] {
  const out: SignalRecord[] = [];
  for (const channel of raw.results) {
    for (const c of channel.clusters) {
      const members = scoped(
        c.sites.map((s) => ({ file: s.file, start: s.line, end: s.line })),
        scope,
        1,
      );
      if (!members) continue;
      out.push({
        source: `uiaudit:${channel.id}`,
        group: `uiaudit-${channel.id}-${c.key}`,
        members,
        score: c.size,
        lines: members.length,
      });
    }
  }
  return out;
}

async function uiauditSignals(tree: string, scope: Scope): Promise<SignalRecord[]> {
  const rawPath = dataPath(ROOT, 'signals', 'uiaudit.raw.json');
  mkdirSync(dirname(rawPath), { recursive: true });
  await runCmd(['bun', join(ROOT, 'scripts', 'uiaudit', 'run.ts'), '--json', rawPath], tree);
  return uiauditRecords(readJson<UiauditRaw>(rawPath), scope);
}

function write(source: Source, records: readonly SignalRecord[]): void {
  const path = dataPath(ROOT, 'signals', `${source}.jsonl`);
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(
    path,
    records.map((r) => JSON.stringify(r)).join('\n') + (records.length ? '\n' : ''),
  );
  console.log(`signals: ${source}: ${records.length} records`);
}

async function main(): Promise<number> {
  const { values: o } = parseArgs({
    options: {
      tree: { type: 'string' },
      db: { type: 'string' },
      source: { type: 'string', multiple: true },
    },
  });
  const tree = resolve(o.tree ?? ROOT);
  const wanted = (o.source ?? [...SOURCES]) as Source[];
  const bad = wanted.filter((s) => !SOURCES.includes(s));
  if (bad.length > 0) {
    console.error(`signals: unknown source ${bad.join(', ')}; use ${SOURCES.join(', ')}`);
    return 2;
  }
  const scope = loadScope();
  const want = (s: Source) => wanted.includes(s);
  if (want('jscpd')) write('jscpd', await jscpdSignals(tree, scope));
  if (want('dupl')) write('dupl', await duplSignals(tree, scope));
  if (want('codegraph')) write('codegraph', await codegraphSignals(tree, scope, o.db));
  if (want('families')) write('families', familySignals(tree, scope));
  if (want('knip')) write('knip', await knipSignals(tree, scope));
  if (want('deadcode')) {
    const [prod, withTests] = [await deadcodeRun(tree, false), await deadcodeRun(tree, true)];
    write('deadcode', deadcodeSignals(tree, scope, prod, withTests));
  }
  if (want('uiaudit')) write('uiaudit', await uiauditSignals(tree, scope));
  return 0;
}

if (import.meta.main) process.exit(await main());
