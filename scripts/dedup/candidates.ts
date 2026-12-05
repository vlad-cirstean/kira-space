#!/usr/bin/env bun
/**
 * Candidates for adjudication: capability clusters, deterministic signals, families, dead code
 * and UI groups, with exemptions applied. Usage: bun scripts/dedup/candidates.ts [--db <index>]
 * Reads testdata/{inventory,reduce,signals,ui}; writes testdata/candidates.json.
 */
import { Database } from 'bun:sqlite';
import { createHash } from 'node:crypto';
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { parseArgs } from 'node:util';
import { dataPath, ROOT, readJson, writeJson } from './config';
import { type Exemption, loadExemptions, pathExemptions } from './exempt';
import { finalLabel, loadRecords } from './reduce';
import {
  type Candidate,
  type CandidateMember,
  type CandidateType,
  type InventoryRecord,
  loadVocabulary,
  type SignalMember,
  type SignalRecord,
  type UiGroup,
} from './schema';

const MAX_MEMBERS = 25;
const ATTACH_SHARE = 0.5;
const DUP_SOURCES = /^(?:jscpd|dupl|codegraph)/;
const HAND_ROLLED_ROLES = new Set([
  'dialog',
  'alertdialog',
  'menu',
  'menubar',
  'tooltip',
  'tablist',
]);

interface Canon {
  capabilities: { id: string; name: string; description: string; labels: string[] }[];
}

/** A candidate before ids, estimates and exemptions. */
export interface Draft {
  type: CandidateType;
  capability: string | null;
  sources: Set<string>;
  members: CandidateMember[];
  extra: Partial<Candidate>;
}

interface Ctx {
  byFile: Map<string, InventoryRecord[]>;
  labels: Map<string, string>;
  wraps: Record<string, string>;
}

export function loadCandidates(tree: string = ROOT): Candidate[] {
  const parsed = readJson<Candidate[] | { candidates: Candidate[] }>(
    dataPath(tree, 'candidates.json'),
  );
  return Array.isArray(parsed) ? parsed : parsed.candidates;
}

function toMember(r: InventoryRecord, label: string): CandidateMember {
  return {
    id: r.id,
    file: r.file,
    line: r.line,
    end: r.end,
    lines: r.lines,
    generic: r.generic,
    label,
  };
}

/** Records overlapping a signal member; a single line takes the innermost record only. */
export function resolveMember(
  byFile: Map<string, InventoryRecord[]>,
  m: SignalMember,
): InventoryRecord[] {
  const hits = (byFile.get(m.file) ?? []).filter((r) => r.line <= m.end && r.end >= m.start);
  if (m.start !== m.end || hits.length < 2) return hits;
  return [hits.reduce((a, b) => (b.end - b.line < a.end - a.line ? b : a))];
}

export function candidateId(ids: readonly string[]): string {
  const sorted = [...ids].sort();
  return `C-${createHash('sha1').update(sorted.join('\n')).digest('hex').slice(0, 8)}`;
}

function estimate(type: CandidateType, members: readonly CandidateMember[]): number {
  const sum = members.reduce((a, m) => a + m.lines, 0);
  if (type === 'dead' || type === 'library') return sum;
  return sum - Math.max(0, ...members.map((m) => m.lines));
}

const variantOf = (label: string) => label.split('.')[2] ?? '';

/** At least 2 members in 2 files; a capability of feature-specific records needs 3 (pattern). */
function capabilityKind(members: readonly CandidateMember[]): 'dup' | 'pattern' | null {
  if (members.length < 2 || new Set(members.map((m) => m.file)).size < 2) return null;
  if (members.some((m) => m.generic)) return 'dup';
  return members.length >= 3 ? 'pattern' : null;
}

/** Chunks of at most 25 sorted by language and file; a stub chunk joins its predecessor. */
export function chunk(members: readonly CandidateMember[]): CandidateMember[][] {
  const sorted = [...members].sort((a, b) =>
    `${a.file.split('.').pop()}\0${a.file}`.localeCompare(`${b.file.split('.').pop()}\0${b.file}`),
  );
  const out: CandidateMember[][] = [];
  for (let i = 0; i < sorted.length; i += MAX_MEMBERS) out.push(sorted.slice(i, i + MAX_MEMBERS));
  if (out.length > 1 && out[out.length - 1].length < 2) {
    const tail = out.pop() ?? [];
    out[out.length - 1].push(...tail);
  }
  return out;
}

function capabilityDrafts(ctx: Ctx, canon: Canon, records: readonly InventoryRecord[]): Draft[] {
  const drafts: Draft[] = [];
  for (const cap of canon.capabilities) {
    const labels = new Set(cap.labels);
    const members = records
      .filter((r) => labels.has(ctx.labels.get(r.id) ?? '') && !ctx.wraps[r.id])
      .map((r) => toMember(r, ctx.labels.get(r.id) ?? r.label));
    const groups = new Map<string, CandidateMember[]>();
    for (const m of members) {
      const key = members.length > MAX_MEMBERS ? variantOf(m.label) : '';
      groups.set(key, [...(groups.get(key) ?? []), m]);
    }
    for (const g of groups.values()) {
      const kind = capabilityKind(g);
      if (!kind) continue;
      drafts.push({
        type: kind,
        capability: cap.id,
        sources: new Set(['inventory']),
        members: g,
        extra: kind === 'pattern' ? { pattern: true } : {},
      });
    }
  }
  return drafts;
}

export function readSignals(tree: string): SignalRecord[] {
  const dir = dataPath(tree, 'signals');
  if (!existsSync(dir)) return [];
  return readdirSync(dir)
    .filter((n) => n.endsWith('.jsonl'))
    .sort()
    .flatMap((n) =>
      readFileSync(join(dir, n), 'utf8')
        .split('\n')
        .filter((l) => l.trim() !== '')
        .map((l) => JSON.parse(l) as SignalRecord),
    );
}

/** Marks `source` on the one capability draft holding every id; false when none does. */
function tagInside(capDrafts: readonly Draft[], ids: ReadonlySet<string>, source: string): boolean {
  for (const d of capDrafts) {
    const have = new Set(d.members.map((m) => m.id));
    if ([...ids].every((id) => have.has(id))) {
      d.sources.add(source);
      return true;
    }
  }
  return false;
}

/** Tags the draft sharing at least half of `ids`; false when none does. */
function attachShare(
  capDrafts: readonly Draft[],
  ids: ReadonlySet<string>,
  source: string,
): boolean {
  let best: Draft | null = null;
  let bestShare = 0;
  for (const d of capDrafts) {
    const have = new Set(d.members.map((m) => m.id));
    const share = [...ids].filter((id) => have.has(id)).length / ids.size;
    if (share > bestShare) [best, bestShare] = [d, share];
  }
  if (!best || bestShare < ATTACH_SHARE) return false;
  best.sources.add(source);
  return true;
}

function membersOf(
  ctx: Ctx,
  s: SignalRecord,
  only?: (m: SignalMember) => boolean,
): CandidateMember[] {
  const seen = new Map<string, CandidateMember>();
  for (const sm of s.members) {
    if (only && !only(sm)) continue;
    for (const r of resolveMember(ctx.byFile, sm)) {
      if (!seen.has(r.id)) seen.set(r.id, toMember(r, ctx.labels.get(r.id) ?? r.label));
    }
  }
  return [...seen.values()];
}

function signalDrafts(
  ctx: Ctx,
  signals: readonly SignalRecord[],
  capDrafts: readonly Draft[],
): Draft[] {
  const out: Draft[] = [];
  for (const s of signals.filter((x) => DUP_SOURCES.test(x.source))) {
    const members = membersOf(ctx, s);
    if (members.length < 2) continue;
    const ids = new Set(members.map((m) => m.id));
    if (attachShare(capDrafts, ids, s.source)) continue;
    out.push({ type: 'dup', capability: null, sources: new Set([s.source]), members, extra: {} });
  }
  return out;
}

export function syntheticMember(m: SignalMember): CandidateMember {
  return {
    id: `${m.file}#${m.symbol ?? ''}@${m.start}`,
    file: m.file,
    line: m.start,
    end: m.end,
    lines: m.end - m.start + 1,
    generic: false,
    label: '',
  };
}

function deadDrafts(
  ctx: Ctx,
  signals: readonly SignalRecord[],
  capDrafts: readonly Draft[],
): Draft[] {
  const out: Draft[] = [];
  for (const s of signals.filter((x) => x.source === 'knip' || x.source === 'deadcode')) {
    const m = s.members[0];
    const hit = resolveMember(ctx.byFile, { ...m, end: m.start })[0];
    const member = hit ? toMember(hit, ctx.labels.get(hit.id) ?? hit.label) : syntheticMember(m);
    if (tagInside(capDrafts, new Set([member.id]), s.source)) continue;
    out.push({
      type: 'dead',
      capability: null,
      sources: new Set([s.source]),
      members: [member],
      extra: { testOnly: s.testOnly ?? false, platformRisk: s.platformRisk ?? false },
    });
  }
  return out;
}

function familyDrafts(
  ctx: Ctx,
  signals: readonly SignalRecord[],
  capDrafts: readonly Draft[],
): Draft[] {
  const out: Draft[] = [];
  for (const s of signals.filter((x) => x.source === 'families')) {
    const prod = (m: SignalMember) => m.class === 'prod';
    const all = membersOf(ctx, s, prod);
    const rolled = membersOf(ctx, s, (m) => prod(m) && m.handRolled === true);
    const parts: [CandidateType, CandidateMember[], number][] = [
      ['library', s.lib ? rolled : [], 1],
      ['family', all, 2],
    ];
    for (const [type, members, min] of parts) {
      if (members.length < min) continue;
      const ids = new Set(members.map((m) => m.id));
      if (tagInside(capDrafts, ids, `families:${s.group}`)) continue;
      for (const part of chunk(members)) {
        out.push({
          type,
          capability: null,
          sources: new Set([`families:${s.group}`]),
          members: part,
          extra: { family: s.group },
        });
      }
    }
  }
  return out;
}

/** A group with 2+ signatures from different components, or a hand-rolled primitive. */
export function isUiCandidate(g: UiGroup): boolean {
  const components = new Set(g.sigs.flatMap((s) => s.components));
  if (g.sigs.length >= 2 && components.size >= 2) return true;
  return g.slot === null && g.role !== null && HAND_ROLLED_ROLES.has(g.role);
}

function uiDrafts(ctx: Ctx, groups: readonly UiGroup[], capDrafts: readonly Draft[]): Draft[] {
  const out: Draft[] = [];
  for (const g of groups.filter(isUiCandidate)) {
    const members = new Map<string, CandidateMember>();
    for (const file of new Set(g.sigs.flatMap((s) => s.components))) {
      const hit = (ctx.byFile.get(file) ?? []).find((r) => r.kind === 'component');
      if (hit) members.set(hit.id, toMember(hit, ctx.labels.get(hit.id) ?? hit.label));
    }
    if (members.size === 0) continue;
    if (tagInside(capDrafts, new Set(members.keys()), `ui:${g.id}`)) continue;
    out.push({
      type: 'ui',
      capability: null,
      sources: new Set(['ui']),
      members: [...members.values()],
      extra: { uiGroup: g.id },
    });
  }
  return out;
}

function uiauditDrafts(
  ctx: Ctx,
  signals: readonly SignalRecord[],
  capDrafts: readonly Draft[],
): Draft[] {
  const out: Draft[] = [];
  for (const s of signals.filter((x) => x.source.startsWith('uiaudit:'))) {
    const members = membersOf(ctx, s);
    if (members.length < 2) continue;
    if (tagInside(capDrafts, new Set(members.map((m) => m.id)), s.source)) continue;
    out.push({ type: 'ui', capability: null, sources: new Set([s.source]), members, extra: {} });
  }
  return out;
}

/** Removes path-exempt members; whole-candidate match returns the exemption id. */
function applyPaths(d: Draft): { exempt: string | null; keep: boolean } {
  const rules = pathExemptions();
  for (const rule of rules) {
    if (d.members.every((m) => rule.res.some((re) => re.test(m.file)))) {
      return { exempt: rule.id, keep: true };
    }
  }
  const matches = (file: string) => rules.some((r) => r.res.some((re) => re.test(file)));
  d.members = d.members.filter((m) => !matches(m.file));
  const min = d.type === 'dead' || d.type === 'library' ? 1 : 2;
  return { exempt: null, keep: d.members.length >= min };
}

/** Methods implementing one interface method from distinct packages (CodeGraph `implements`). */
export function interfaceParallel(db: Database, members: readonly CandidateMember[]): boolean {
  if (members.length < 2) return false;
  const keysOf = (m: CandidateMember): Set<string> => {
    const rows = db
      .query(
        `select distinct i.id as iface, n.name as name
           from nodes n
           join edges c on c.target = n.id and c.kind = 'contains'
           join edges impl on impl.source = c.source and impl.kind = 'implements'
           join nodes i on i.id = impl.target
           join edges ic on ic.source = i.id and ic.kind = 'contains'
           join nodes im on im.id = ic.target and im.name = n.name
          where n.kind = 'method' and n.file_path = ? and n.start_line = ?`,
      )
      .all(m.file, m.line) as { iface: string; name: string }[];
    return new Set(rows.map((r) => `${r.iface}#${r.name}`));
  };
  const [first, ...rest] = members.map(keysOf);
  const shared = [...first].filter((k) => rest.every((s) => s.has(k)));
  const dirs = new Set(members.map((m) => dirname(m.file)));
  return shared.length > 0 && dirs.size === members.length;
}

export function finalize(
  drafts: readonly Draft[],
  entries: readonly Exemption[],
  db: Database | null,
): Candidate[] {
  const byId = new Map<string, Candidate>();
  const byDesignIds = new Set(entries.filter((e) => e.kind === 'candidate').map((e) => e.id));
  for (const d of drafts) {
    const original = d.members;
    const { exempt, keep } = applyPaths(d);
    if (!keep) continue;
    const members = exempt ? original : d.members;
    const id = candidateId(members.map((m) => m.id));
    const interfaceOk =
      !exempt && db !== null && d.type === 'dup' && interfaceParallel(db, members) ? 'E1' : null;
    const next: Candidate = {
      id,
      type: d.type,
      capability: d.capability,
      sources: [...d.sources].sort(),
      members: [...members].sort((a, b) =>
        a.file < b.file ? -1 : a.file > b.file ? 1 : a.line - b.line,
      ),
      estLines: estimate(d.type, members),
      exempt: exempt ?? interfaceOk ?? (byDesignIds.has(`E-${id}`) ? `E-${id}` : null),
      ...d.extra,
    };
    const prior = byId.get(id);
    if (prior) prior.sources = [...new Set([...prior.sources, ...next.sources])].sort();
    else byId.set(id, next);
  }
  return [...byId.values()].sort((a, b) => (a.id < b.id ? -1 : 1));
}

function main(): number {
  const { values: o } = parseArgs({ options: { db: { type: 'string' } } });
  const records = loadRecords();
  if (records.length === 0) {
    console.error('candidates: no inventory records');
    return 1;
  }
  const vocab = loadVocabulary();
  const byFile = new Map<string, InventoryRecord[]>();
  for (const r of records) byFile.set(r.file, [...(byFile.get(r.file) ?? []), r]);
  const wrapsPath = dataPath(ROOT, 'reduce', 'wraps.json');
  const ctx: Ctx = {
    byFile,
    labels: new Map(records.map((r) => [r.id, finalLabel(r, vocab)])),
    wraps: existsSync(wrapsPath) ? readJson<Record<string, string>>(wrapsPath) : {},
  };
  const canonDir = dataPath(ROOT, 'reduce', 'canon');
  const canons = existsSync(canonDir)
    ? readdirSync(canonDir)
        .filter((n) => n.endsWith('.json'))
        .sort()
        .map((n) => readJson<Canon>(join(canonDir, n)))
    : [];
  const capDrafts = canons.flatMap((c) => capabilityDrafts(ctx, c, records));
  const signals = readSignals(ROOT);
  const uiPath = dataPath(ROOT, 'ui', 'groups.json');
  const groups = existsSync(uiPath) ? readJson<UiGroup[]>(uiPath) : [];
  const drafts = [
    ...capDrafts,
    ...signalDrafts(ctx, signals, capDrafts),
    ...familyDrafts(ctx, signals, capDrafts),
    ...deadDrafts(ctx, signals, capDrafts),
    ...uiDrafts(ctx, groups, capDrafts),
    ...uiauditDrafts(ctx, signals, capDrafts),
  ];
  const dbPath = resolve(o.db ?? join(ROOT, '.codegraph', 'codegraph.db'));
  const db = existsSync(dbPath) ? new Database(dbPath, { readonly: true }) : null;
  if (!db) console.error(`candidates: no index at ${dbPath}, interface exemption E1 skipped`);
  const candidates = finalize(drafts, loadExemptions(), db);
  writeJson(dataPath(ROOT, 'candidates.json'), { candidates });
  const count = (t: CandidateType) => candidates.filter((c) => c.type === t).length;
  console.log(
    `candidates: ${candidates.length} (dup ${count('dup')}, pattern ${count('pattern')}, ` +
      `family ${count('family')}, library ${count('library')}, dead ${count('dead')}, ` +
      `ui ${count('ui')}), exempt ${candidates.filter((c) => c.exempt).length}`,
  );
  return 0;
}

if (import.meta.main) process.exit(main());
