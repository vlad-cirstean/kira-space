#!/usr/bin/env bun
/**
 * Repo-wide signal sweep: selects the top-ranked clusters of the committed signals for
 * adjudication.
 * Usage: bun scripts/dedup/sweep.ts [--db <index>] [--base <rev>]   select, write selection.json
 *        bun scripts/dedup/sweep.ts --verify                         recheck every sweep candidate
 *        bun scripts/dedup/sweep.ts --report                         write the sweep report
 * Reads testdata/{signals,candidates.json,ledger.json}; appends `sweep:*` candidates to
 * testdata/candidates.json and writes testdata/sweep/selection.json. A rerun replaces its own.
 */
import { Database } from 'bun:sqlite';
import { existsSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { parseArgs } from 'node:util';
import { type Draft, finalize, loadCandidates, readSignals, syntheticMember } from './candidates';
import { dataPath, PLANS_DIR, ROOT, readJson, resolveRev, writeJson } from './config';
import { type Exemption, loadExemptions, pathExemptions } from './exempt';
import type { LedgerEntry } from './ledger';
import { unionLines } from './ratchet';
import type { Candidate, CandidateMember, SignalMember, SignalRecord } from './schema';

export const MAX_MEMBERS = 25;
export const OVERLAP_SHARE = 0.5;
export const DUP_SLOTS = 80;
export const DUP_MEMBER_LINES = 13_500;
export const PROD_FLOOR = 0.4;
export const UI_SLOTS = 24;
export const UI_MIN_FILES = 3;
export const LIBRARY_SLOTS = 12;
export const DEAD_SLOTS = 40;
export const FRESH_BUDGET = 5_500_000;

const DUP_SOURCES = /^(?:jscpd|dupl|codegraph)/;
const SYMBOL_KINDS = "('function','method','component')";
const TRACKS = ['dup', 'ui', 'library', 'dead'] as const;
type Track = (typeof TRACKS)[number];
type Cls = 'prod' | 'test' | 'mixed';

export interface Range {
  file: string;
  start: number;
  end: number;
}

/** Overlapping lines over the shorter range's length; 0 across files. */
export function overlapShare(a: Range, b: Range): number {
  if (a.file !== b.file) return 0;
  const lines = Math.min(a.end, b.end) - Math.max(a.start, b.start) + 1;
  if (lines <= 0) return 0;
  return lines / Math.min(a.end - a.start + 1, b.end - b.start + 1);
}

export const overlaps = (a: Range, b: Range): boolean => overlapShare(a, b) >= OVERLAP_SHARE;

/** Keeps the longer range of every overlapping pair. */
export function dedupeRanges<M extends Range>(members: readonly M[]): M[] {
  const kept: M[] = [];
  const bySize = [...members].sort(
    (a, b) =>
      b.end - b.start - (a.end - a.start) ||
      (a.file < b.file ? -1 : a.file > b.file ? 1 : a.start - b.start),
  );
  for (const m of bySize) if (!kept.some((k) => overlaps(k, m))) kept.push(m);
  return kept;
}

export interface Group<M extends Range> {
  sources: string[];
  members: M[];
}

/**
 * Union-find over groups: two join when a member of each overlaps. A join that would leave more
 * than `cap` deduped members is skipped, so one shared helper cannot chain the repo into a cluster.
 */
export function clusterGroups<M extends Range>(
  groups: readonly Group<M>[],
  cap: number = MAX_MEMBERS,
): Group<M>[] {
  const parent = groups.map((_, i) => i);
  const sets = groups.map((g) => ({
    sources: new Set(g.sources),
    members: dedupeRanges(g.members),
  }));
  const find = (i: number): number => {
    while (parent[i] !== i) {
      parent[i] = parent[parent[i]];
      i = parent[i];
    }
    return i;
  };
  const byFile = new Map<string, { g: number; m: M }[]>();
  groups.forEach((grp, g) => {
    for (const m of grp.members) byFile.set(m.file, [...(byFile.get(m.file) ?? []), { g, m }]);
  });
  const edges = new Set<string>();
  for (const list of byFile.values()) {
    list.sort((a, b) => a.m.start - b.m.start);
    for (const [i, a] of list.entries()) {
      for (let j = i + 1; j < list.length && list[j].m.start <= a.m.end; j++) {
        const b = list[j];
        if (a.g !== b.g && overlaps(a.m, b.m)) {
          edges.add(`${Math.min(a.g, b.g)}\0${Math.max(a.g, b.g)}`);
        }
      }
    }
  }
  const ordered = [...edges]
    .map((e) => e.split('\0').map(Number))
    .sort((x, y) => x[0] - y[0] || x[1] - y[1]);
  for (const [a, b] of ordered) {
    const ra = find(a);
    const rb = find(b);
    if (ra === rb) continue;
    const members = dedupeRanges([...sets[ra].members, ...sets[rb].members]);
    if (members.length > cap) continue;
    parent[rb] = ra;
    sets[ra] = { sources: new Set([...sets[ra].sources, ...sets[rb].sources]), members };
  }
  return groups.flatMap((_, i) =>
    find(i) === i ? [{ sources: [...sets[i].sources].sort(), members: sets[i].members }] : [],
  );
}

export interface Ref {
  id: string;
  members: Range[];
}

/** True when `share` or more of `members` overlap a member of one reference candidate. */
export function overlapsRef(members: readonly Range[], refs: readonly Ref[]): boolean {
  if (members.length === 0) return false;
  return refs.some(
    (r) =>
      members.filter((m) => r.members.some((x) => overlaps(m, x))).length / members.length >=
      OVERLAP_SHARE,
  );
}

export interface Scored {
  id: string;
  score: number;
  memberLines: number;
  cls: Cls;
}

/** By score within both caps; `floorShare` of the slots go to prod or mixed items first. */
export function selectRanked<T extends Scored>(
  items: readonly T[],
  slots: number,
  lines: number,
  floorShare = 0,
): T[] {
  const ranked = [...items].sort((a, b) => b.score - a.score || (a.id < b.id ? -1 : 1));
  const chosen = new Set<T>();
  let used = 0;
  const take = (it: T): void => {
    if (chosen.size >= slots || used + it.memberLines > lines) return;
    chosen.add(it);
    used += it.memberLines;
  };
  const floor = Math.ceil(slots * floorShare);
  let prod = 0;
  for (const it of ranked) {
    if (prod >= floor) break;
    if (it.cls === 'test') continue;
    const before = chosen.size;
    take(it);
    if (chosen.size > before) prod++;
  }
  for (const it of ranked) if (!chosen.has(it)) take(it);
  return ranked.filter((it) => chosen.has(it));
}

export const classOf = (classes: readonly (string | undefined)[]): Cls => {
  const test = classes.filter((c) => c === 'test').length;
  if (test === 0) return 'prod';
  return test === classes.length ? 'test' : 'mixed';
};

const asRange = (m: CandidateMember): Range => ({ file: m.file, start: m.line, end: m.end });
const memberLines = (c: Candidate): number => unionLines(c.members.map(asRange));
const fileCount = (c: Candidate): number => new Set(c.members.map((m) => m.file)).size;

interface Ctx {
  db: Database | null;
  isExempt: (file: string) => boolean;
  exemptions: Exemption[];
  /** Candidates already adjudicated (ledger entries), with the ids of all other known ones. */
  refs: Ref[];
  knownIds: Set<string>;
  /** File class (`prod` or `test`) as the signals report it. */
  fileClass: Map<string, string>;
}

type Resolve = (m: SignalMember) => CandidateMember;

/**
 * Innermost function, method or component holding the range. A symbol at most twice the range is
 * the member whole (so interface parallels resolve); a bigger one only names the range.
 */
export function makeResolver(db: Database | null): Resolve {
  const q = db?.query(
    `select name, start_line as s, end_line as e from nodes
      where file_path = ? and kind in ${SYMBOL_KINDS} and start_line <= ? and end_line >= ?
      order by end_line - start_line limit 1`,
  );
  return (m) => {
    const hit = q?.get(m.file, m.start, m.end) as { name: string; s: number; e: number } | null;
    if (!hit) return syntheticMember(m);
    const span = m.end - m.start + 1;
    if (hit.e - hit.s + 1 <= 2 * span) {
      return {
        id: `${m.file}#${hit.name}@${hit.s}`,
        file: m.file,
        line: hit.s,
        end: hit.e,
        lines: hit.e - hit.s + 1,
        generic: false,
        label: '',
      };
    }
    return syntheticMember({ ...m, symbol: hit.name });
  };
}

function uniqueMembers(ms: readonly CandidateMember[]): CandidateMember[] {
  return [...new Map(ms.map((m) => [m.id, m])).values()];
}

const top = (ms: CandidateMember[]): CandidateMember[] =>
  ms.length <= MAX_MEMBERS ? ms : [...ms].sort((a, b) => b.lines - a.lines).slice(0, MAX_MEMBERS);

interface Dropped {
  exempt: number;
  ledger: number;
  small: number;
}

interface Pick extends Scored {
  candidate: Candidate;
  cls: Cls;
}

export interface TrackResult {
  pool: number;
  picks: Pick[];
  dropped: Dropped;
  selected: Pick[];
}

/** Path rules, then fewer than `min` files means dropped. */
function liveMembers<M extends Range>(
  ctx: Ctx,
  ms: readonly M[],
  min: number,
  dropped: Dropped,
): M[] | null {
  const files = (xs: readonly M[]) => new Set(xs.map((m) => m.file)).size;
  if (files(ms) < min) {
    dropped.small++;
    return null;
  }
  const live = ms.filter((m) => !ctx.isExempt(m.file));
  if (files(live) < min) {
    dropped.exempt++;
    return null;
  }
  return live;
}

/** Finalizes drafts, then drops exempt, known and ledger-overlapping candidates (rule 4). */
function settle(
  ctx: Ctx,
  drafts: readonly Draft[],
  score: (c: Candidate) => number,
  dropped: Dropped,
): Pick[] {
  const picks: Pick[] = [];
  for (const c of finalize(drafts, ctx.exemptions, ctx.db)) {
    if (c.exempt !== null || foreignExemption(ctx, c)) dropped.exempt++;
    else if (known(ctx, c)) dropped.ledger++;
    else {
      const cls = classOf(c.members.map((m) => ctx.fileClass.get(m.file)));
      picks.push({ id: c.id, score: score(c), memberLines: memberLines(c), cls, candidate: c });
    }
  }
  return picks;
}

const known = (ctx: Ctx, c: Candidate): boolean =>
  ctx.knownIds.has(c.id) || overlapsRef(c.members.map(asRange), ctx.refs);

/** An `E-` candidate exemption naming half or more of the members. */
function foreignExemption(ctx: Ctx, c: Candidate): boolean {
  const ids = new Set(c.members.map((m) => m.id));
  return ctx.exemptions.some(
    (e) =>
      e.kind === 'candidate' &&
      e.id !== `E-${c.id}` &&
      (e.members ?? []).filter((id) => ids.has(id)).length / ids.size >= OVERLAP_SHARE,
  );
}

function dupTrack(ctx: Ctx, signals: readonly SignalRecord[], resolveMember: Resolve): TrackResult {
  const dropped: Dropped = { exempt: 0, ledger: 0, small: 0 };
  const groups: Group<SignalMember>[] = [];
  for (const s of signals.filter((x) => DUP_SOURCES.test(x.source))) {
    const live = liveMembers(ctx, s.members, 2, dropped);
    if (live) groups.push({ sources: [s.source], members: live });
  }
  const drafts: Draft[] = [];
  for (const cl of clusterGroups(groups)) {
    const members = top(uniqueMembers(cl.members.map(resolveMember)));
    if (new Set(members.map((m) => m.file)).size < 2) {
      dropped.small++;
      continue;
    }
    drafts.push({
      type: 'dup',
      capability: null,
      sources: new Set(cl.sources),
      members,
      extra: {},
    });
  }
  const picks = settle(
    ctx,
    drafts,
    (c) => Math.max(...c.members.map((m) => m.lines)) * c.members.length * fileCount(c),
    dropped,
  );
  const selected = selectRanked(picks, DUP_SLOTS, DUP_MEMBER_LINES, PROD_FLOOR);
  return { pool: picks.length, picks, dropped, selected };
}

function uiTrack(ctx: Ctx, signals: readonly SignalRecord[], resolveMember: Resolve): TrackResult {
  const dropped: Dropped = { exempt: 0, ledger: 0, small: 0 };
  const drafts: Draft[] = [];
  for (const s of signals.filter((x) => x.source.startsWith('uiaudit:'))) {
    const live = liveMembers(ctx, s.members, UI_MIN_FILES, dropped);
    if (!live) continue;
    drafts.push({
      type: 'ui',
      capability: null,
      sources: new Set([s.source]),
      members: top(uniqueMembers(live.map(resolveMember))),
      extra: {},
    });
  }
  const picks = settle(ctx, drafts, (c) => c.members.length * fileCount(c), dropped);
  return {
    pool: picks.length,
    picks,
    dropped,
    selected: selectRanked(picks, UI_SLOTS, Number.POSITIVE_INFINITY),
  };
}

/** Chunks of at most 25 by file, so one family or package never makes a 100-member candidate. */
function chunks(ms: CandidateMember[]): CandidateMember[][] {
  const sorted = [...ms].sort((a, b) =>
    a.file < b.file ? -1 : a.file > b.file ? 1 : a.line - b.line,
  );
  const out: CandidateMember[][] = [];
  for (let i = 0; i < sorted.length; i += MAX_MEMBERS) out.push(sorted.slice(i, i + MAX_MEMBERS));
  return out;
}

function libraryTrack(
  ctx: Ctx,
  signals: readonly SignalRecord[],
  resolveMember: Resolve,
): TrackResult {
  const dropped: Dropped = { exempt: 0, ledger: 0, small: 0 };
  const drafts: Draft[] = [];
  for (const s of signals.filter((x) => x.source === 'families' && x.lib)) {
    const rolled = s.members.filter((m) => m.class === 'prod' && m.handRolled === true);
    const live = liveMembers(ctx, rolled, 1, dropped);
    if (!live) continue;
    for (const part of chunks(uniqueMembers(live.map(resolveMember)))) {
      drafts.push({
        type: 'library',
        capability: null,
        sources: new Set([`families:${s.group}`]),
        members: part,
        extra: { family: s.group },
      });
    }
  }
  const picks = settle(ctx, drafts, (c) => c.estLines, dropped);
  return {
    pool: picks.length,
    picks,
    dropped,
    selected: selectRanked(picks, LIBRARY_SLOTS, Number.POSITIVE_INFINITY),
  };
}

function deadTrack(
  ctx: Ctx,
  signals: readonly SignalRecord[],
  resolveMember: Resolve,
): TrackResult {
  const dropped: Dropped = { exempt: 0, ledger: 0, small: 0 };
  const byDir = new Map<string, { m: CandidateMember; testOnly: boolean }[]>();
  for (const s of signals.filter((x) => x.source === 'deadcode')) {
    const m = s.members[0];
    if (m.class !== 'prod' || s.platformRisk) {
      dropped.small++;
      continue;
    }
    if (ctx.isExempt(m.file)) {
      dropped.exempt++;
      continue;
    }
    const dir = dirname(m.file);
    const member = resolveMember({ ...m, end: m.start });
    byDir.set(dir, [...(byDir.get(dir) ?? []), { m: member, testOnly: s.testOnly ?? false }]);
  }
  const drafts: Draft[] = [];
  for (const rows of byDir.values()) {
    const testOnly = new Map(rows.map((r) => [r.m.id, r.testOnly]));
    for (const part of chunks(uniqueMembers(rows.map((r) => r.m)))) {
      drafts.push({
        type: 'dead',
        capability: null,
        sources: new Set(['deadcode']),
        members: part,
        extra: { testOnly: part.every((m) => testOnly.get(m.id)), platformRisk: false },
      });
    }
  }
  const picks = settle(ctx, drafts, (c) => c.estLines, dropped);
  return {
    pool: picks.length,
    picks,
    dropped,
    selected: selectRanked(picks, DEAD_SLOTS, Number.POSITIVE_INFINITY),
  };
}

interface SelectionFile {
  base: string;
  budget: { freshTokens: number; candidates: number };
  tracks: Record<
    Track,
    {
      pool: number;
      selected: {
        id: string;
        rank: number;
        score: number;
        estLines: number;
        memberLines: number;
        class: Cls;
      }[];
      dropped: Dropped;
      deferred: string[];
    }
  >;
}

const SELECTION = () => dataPath(ROOT, 'sweep', 'selection.json');
const isSweep = (c: Candidate): boolean => c.sources.some((s) => s.startsWith('sweep:'));

function context(db: Database | null): Ctx {
  const rules = pathExemptions();
  const ledgerPath = dataPath(ROOT, 'ledger.json');
  const ledgerIds = new Set(
    existsSync(ledgerPath)
      ? readJson<{ entries: LedgerEntry[] }>(ledgerPath).entries.map((e) => e.candidate)
      : [],
  );
  const base = loadCandidates().filter((c) => !isSweep(c));
  return {
    db,
    isExempt: (file) => rules.some((r) => r.res.some((re) => re.test(file))),
    exemptions: loadExemptions(),
    refs: base
      .filter((c) => ledgerIds.has(c.id))
      .map((c) => ({ id: c.id, members: c.members.map(asRange) })),
    knownIds: new Set([...ledgerIds, ...base.map((c) => c.id)]),
    fileClass: new Map(
      readSignals(ROOT).flatMap((s) =>
        s.members.flatMap((m) => (m.class ? [[m.file, m.class] as const] : [])),
      ),
    ),
  };
}

/** Runs the four tracks over the committed signals; writes nothing. */
export function compute(dbOpt?: string): Record<Track, TrackResult> {
  const dbPath = resolve(dbOpt ?? join(ROOT, '.codegraph', 'codegraph.db'));
  const db = existsSync(dbPath) ? new Database(dbPath, { readonly: true }) : null;
  if (!db) console.error(`sweep: no index at ${dbPath}, members stay range-only`);
  const ctx = context(db);
  const signals = readSignals(ROOT);
  const resolveMember = makeResolver(db);
  return {
    dup: dupTrack(ctx, signals, resolveMember),
    ui: uiTrack(ctx, signals, resolveMember),
    library: libraryTrack(ctx, signals, resolveMember),
    dead: deadTrack(ctx, signals, resolveMember),
  };
}

function select(o: { db?: string; base?: string }): number {
  const results = compute(o.db);
  const gatePath = dataPath(ROOT, 'gate.json');
  const base = o.base
    ? resolveRev(o.base)
    : existsSync(gatePath)
      ? readJson<{ base: string }>(gatePath).base
      : resolveRev('HEAD');
  const sel: SelectionFile = {
    base,
    budget: {
      freshTokens: FRESH_BUDGET,
      candidates: DUP_SLOTS + UI_SLOTS + LIBRARY_SLOTS + DEAD_SLOTS,
    },
    tracks: {} as SelectionFile['tracks'],
  };
  const added: Candidate[] = [];
  for (const t of TRACKS) {
    const r = results[t];
    sel.tracks[t] = {
      pool: r.pool,
      selected: r.selected.map((p, i) => ({
        id: p.id,
        rank: i + 1,
        score: p.score,
        estLines: p.candidate.estLines,
        memberLines: p.memberLines,
        class: p.cls,
      })),
      dropped: r.dropped,
      deferred: [],
    };
    for (const p of r.selected) {
      added.push({ ...p.candidate, sources: [...new Set([`sweep:${t}`, ...p.candidate.sources])] });
    }
  }
  const unique = [...new Map(added.map((c) => [c.id, c])).values()];
  const kept = loadCandidates().filter((c) => !isSweep(c));
  const clash = unique.filter((c) => kept.some((k) => k.id === c.id));
  if (clash.length > 0) {
    console.error(
      `sweep: ${clash.length} selected ids already in candidates.json, first ${clash[0].id}`,
    );
    return 1;
  }
  writeJson(dataPath(ROOT, 'candidates.json'), { candidates: [...kept, ...unique] });
  writeJson(SELECTION(), sel);
  for (const t of TRACKS) {
    const r = results[t];
    console.log(
      `sweep: ${t} pool ${r.pool}, selected ${r.selected.length}, member lines ` +
        `${r.selected.reduce((a, p) => a + p.memberLines, 0)}, dropped ${JSON.stringify(r.dropped)}`,
    );
  }
  const prod = results.dup.selected.filter((p) => p.cls !== 'test').length;
  console.log(`sweep: ${unique.length} candidates appended, dup prod-or-mixed ${prod}`);
  return 0;
}

/** Breaches of rules 1-4 for one sweep candidate. */
export function breaches(
  c: Candidate,
  isExempt: (file: string) => boolean,
  refs: readonly Ref[],
  knownIds: ReadonlySet<string>,
): string[] {
  const out: string[] = [];
  const bad = c.members.filter((m) => isExempt(m.file));
  if (bad.length > 0) out.push(`path-exempt member ${bad[0].file}`);
  const min = c.type === 'dead' || c.type === 'library' ? 1 : c.type === 'ui' ? UI_MIN_FILES : 2;
  const files = fileCount(c);
  if (c.type === 'dead' || c.type === 'library' ? c.members.length < min : files < min) {
    out.push(
      `${c.type === 'dead' || c.type === 'library' ? c.members.length : files} below minimum ${min}`,
    );
  }
  if (c.members.length > MAX_MEMBERS) out.push(`${c.members.length} members, cap ${MAX_MEMBERS}`);
  if (c.exempt !== null) out.push(`exempt ${c.exempt}`);
  if (knownIds.has(c.id)) out.push('id already in the ledger or candidates');
  if (overlapsRef(c.members.map(asRange), refs)) out.push('overlaps a ledger candidate');
  return out;
}

function verify(): number {
  const ctx = context(null);
  const sweep = loadCandidates().filter(isSweep);
  let bad = 0;
  for (const c of sweep) {
    const found = [...breaches(c, ctx.isExempt, ctx.refs, ctx.knownIds)];
    if (foreignExemption(ctx, c)) found.push('matches an E- exemption');
    for (const f of found) console.error(`sweep: ${c.id} ${f}`);
    bad += found.length;
  }
  console.log(`sweep: verified ${sweep.length} candidates, ${bad} breaches`);
  return bad > 0 ? 1 : 0;
}

function signalCounts(): string[] {
  const dir = dataPath(ROOT, 'signals');
  if (!existsSync(dir)) return [];
  return readdirSync(dir)
    .filter((n) => n.endsWith('.jsonl'))
    .sort()
    .map((n) => {
      const lines = readFileSync(join(dir, n), 'utf8')
        .split('\n')
        .filter((l) => l.trim() !== '');
      return `| ${n.replace('.jsonl', '')} | ${lines.length} |`;
    });
}

function report(): number {
  if (!existsSync(SELECTION())) {
    console.error('sweep: no selection.json, run dup:sweep first');
    return 1;
  }
  const sel = readJson<SelectionFile>(SELECTION());
  const ledgerPath = dataPath(ROOT, 'ledger.json');
  const ledger = new Map(
    existsSync(ledgerPath)
      ? readJson<{ entries: LedgerEntry[] }>(ledgerPath).entries.map((e) => [e.candidate, e])
      : [],
  );
  const spendPath = dataPath(ROOT, 'sweep', 'spend.jsonl');
  const spend = existsSync(spendPath)
    ? readFileSync(spendPath, 'utf8')
        .split('\n')
        .filter((l) => l.trim() !== '')
        .map((l) => JSON.parse(l) as { unit: string; fresh: number; total: number })
    : [];
  const sum = (k: 'fresh' | 'total') => spend.reduce((a, s) => a + s[k], 0);
  const out = [
    '# P807 sweep',
    '',
    `Base ${sel.base}. Budget ${sel.budget.freshTokens} fresh tokens, ${sel.budget.candidates} candidates.`,
    '',
    '## W1 signal records',
    '',
    '| source | records |',
    '|--------|---------|',
    ...signalCounts(),
    '',
    '## Selection',
    '',
    '| track | pool | selected | member lines | exempt | ledger | small | deferred |',
    '|-------|------|----------|--------------|--------|--------|-------|----------|',
  ];
  for (const t of TRACKS) {
    const r = sel.tracks[t];
    out.push(
      `| ${t} | ${r.pool} | ${r.selected.length} | ${r.selected.reduce((a, s) => a + s.memberLines, 0)} | ${r.dropped.exempt} | ${r.dropped.ledger} | ${r.dropped.small} | ${r.deferred.length} |`,
    );
  }
  const prod = sel.tracks.dup.selected.filter((s) => s.class !== 'test').length;
  out.push('', `Dup prod or mixed: ${prod} of ${sel.tracks.dup.selected.length}.`, '');
  out.push(
    '## Spend',
    '',
    `${spend.length} units, ${sum('fresh')} fresh, ${sum('total')} total tokens.`,
    '',
  );
  out.push(
    '## Round-2 decisions',
    '',
    '| track | adjudicated | decisions |',
    '|-------|-------------|-----------|',
  );
  for (const t of TRACKS) {
    const entries = sel.tracks[t].selected.flatMap((s) => ledger.get(s.id) ?? []);
    const judged = entries.filter((e) => e.decision !== null);
    const by = new Map<string, number>();
    for (const e of judged) by.set(e.decision as string, (by.get(e.decision as string) ?? 0) + 1);
    const dec = [...by].sort(([a], [b]) => (a < b ? -1 : 1)).map(([k, n]) => `${k} ${n}`);
    out.push(
      `| ${t} | ${judged.length} of ${sel.tracks[t].selected.length} | ${dec.join(', ') || '-'} |`,
    );
  }
  writeFileSync(join(PLANS_DIR, 'P807-sweep.md'), `${out.join('\n')}\n`);
  console.log(`sweep: wrote ${join(PLANS_DIR, 'P807-sweep.md')}`);
  return 0;
}

function main(): number {
  const { values: o } = parseArgs({
    options: {
      db: { type: 'string' },
      base: { type: 'string' },
      verify: { type: 'boolean', default: false },
      report: { type: 'boolean', default: false },
    },
  });
  if (o.verify) return verify();
  if (o.report) return report();
  return select(o);
}

if (import.meta.main) process.exit(main());
