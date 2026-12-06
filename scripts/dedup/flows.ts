/**
 * Flow rows of the capability index: an entry symbol plus the same-directory helpers it drives
 * (CodeGraph `calls` and `references` edges), one row per flow. Files `index/flows/<slug>.tsv`,
 * format in docs/DEV_ENVIRONMENT.md "Capability index".
 */
import type { Database } from 'bun:sqlite';
import { createHash } from 'node:crypto';
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import {
  baseOf,
  CAP_BYTES,
  dirOf,
  embedText,
  type Index,
  joinPath,
  MAX_DESC,
  MAX_FILE_BYTES,
  type Row,
  rowKeys,
  serialize,
  slugOf,
  totalBytes,
} from './capindex';
import { byCodepoint } from './config';
import { classify } from './files';
import { splitWords } from './words';

export const FLOW_SRC = ['c', 'G', 'F', 'g', 'f'] as const;
export type FlowSrc = (typeof FLOW_SRC)[number];

export interface Flow {
  /** Row key `file#symbol~n` of the entry. */
  entry: string;
  /** Row keys of the members, breadth-first. */
  members: string[];
  /** Entry line, for display. */
  line: number;
  /** `-` when src is `c`: label and description then come from the entry row. */
  label: string;
  desc: string;
  src: FlowSrc;
  hash: string;
}

/** Caller key to callee key to first call line; body size in lines per row key. */
export interface FlowGraph {
  calls: Map<string, Map<string, number>>;
  size: Map<string, number>;
}

const DEPTH = 3;
const MAX_MEMBERS = 8;
const MAX_FAN_IN = 3;
const MIN_BODY = 3;
const MIN_BIG = 2;
const HEX12 = /^[0-9a-f]{12}$/;
const TARGET_KINDS = "('function', 'method', 'component', 'class')";
const FLOWS = 'flows';

export const fileOfKey = (key: string): string => key.slice(0, key.indexOf('#'));
export const nameOfKey = (key: string): string =>
  key.slice(key.indexOf('#') + 1, key.lastIndexOf('~'));
const occurrenceOf = (key: string): number => Number(key.slice(key.lastIndexOf('~') + 1));
const classOf = (file: string): string => classify(file, null, new Set()).class;
/** Composed and fresh AI flows carry a hash that must match their rows. */
const hashed = (s: FlowSrc): boolean => s === 'c' || s === 'G' || s === 'F';

/** Graph of the rows: edges and body sizes of every row that maps to a CodeGraph node. */
export function loadGraph(rows: readonly Row[], db: Database): FlowGraph {
  const keys = rowKeys(rows);
  const at = new Map(rows.map((r, i) => [`${r.file}\0${r.symbol}\0${r.line}`, keys[i]]));
  const idKey = new Map<string, string>();
  const size = new Map<string, number>();
  const nodes = db.query('select id, file_path, name, start_line, end_line from nodes').all() as {
    id: string;
    file_path: string;
    name: string;
    start_line: number;
    end_line: number;
  }[];
  for (const n of nodes) {
    const key = at.get(`${n.file_path}\0${n.name.replace(/\s+/g, ' ')}\0${n.start_line}`);
    if (key === undefined || /\s/.test(nameOfKey(key))) continue;
    idKey.set(n.id, key);
    size.set(key, n.end_line - n.start_line + 1);
  }
  const calls = new Map<string, Map<string, number>>();
  const edges = db
    .query(
      `select e.source s, e.target t, e.line l from edges e join nodes t on t.id = e.target where e.kind in ('calls', 'references') and t.kind in ${TARGET_KINDS}`,
    )
    .all() as { s: string; t: string; l: number | null }[];
  for (const e of edges) {
    const from = idKey.get(e.s);
    const to = idKey.get(e.t);
    if (from === undefined || to === undefined || from === to) continue;
    const out = calls.get(from) ?? new Map<string, number>();
    out.set(to, Math.min(out.get(to) ?? Number.POSITIVE_INFINITY, e.l ?? 0));
    calls.set(from, out);
  }
  return { calls, size };
}

/** First 12 hex of sha1 over the sorted `symbol:bodyHash` of the given row keys. */
export function flowHash(keys: readonly string[], hashOf: (key: string) => string): string {
  const parts = keys.map((k) => `${nameOfKey(k)}:${hashOf(k)}`).sort(byCodepoint);
  return createHash('sha1').update(parts.join('\n')).digest('hex').slice(0, 12);
}

/** Members of the entry: same-directory, same-class callees of fan-in at most 3, depth 3, cap 8. */
function grow(
  entry: string,
  graph: FlowGraph,
  callers: ReadonlyMap<string, Set<string>>,
): string[] {
  const dir = dirOf(fileOfKey(entry));
  const cls = classOf(fileOfKey(entry));
  const members: string[] = [];
  const seen = new Set([entry]);
  const eligible = (c: string) =>
    !seen.has(c) &&
    dirOf(fileOfKey(c)) === dir &&
    classOf(fileOfKey(c)) === cls &&
    (callers.get(c)?.size ?? 0) <= MAX_FAN_IN;
  let level = [entry];
  for (let depth = 0; depth < DEPTH; depth++) {
    const next: string[] = [];
    for (const node of level) {
      const callees = [...(graph.calls.get(node) ?? [])].sort(
        ([a, x], [b, y]) => x - y || byCodepoint(a, b),
      );
      for (const [c] of callees) {
        if (!eligible(c)) continue;
        seen.add(c);
        members.push(c);
        next.push(c);
        if (members.length >= MAX_MEMBERS) return members;
      }
    }
    level = next;
  }
  return members;
}

/** Flows of the rows, entries in key order: deterministic grouping, labels left `-`. */
export function buildFlows(rows: readonly Row[], graph: FlowGraph): Flow[] {
  const keys = rowKeys(rows);
  const at = new Map(keys.map((k, i) => [k, rows[i]]));
  const callers = new Map<string, Set<string>>();
  for (const [from, to] of graph.calls)
    for (const c of to.keys()) callers.set(c, (callers.get(c) ?? new Set()).add(from));
  const grown = new Map<string, string[]>();
  for (const e of [...graph.calls.keys()].sort(byCodepoint)) {
    const m = grow(e, graph, callers);
    if (m.filter((k) => (graph.size.get(k) ?? 0) >= MIN_BODY).length >= MIN_BIG) grown.set(e, m);
  }
  // A flow whose only caller flow adds nothing but that caller is the caller's flow already.
  const wrapped = (e: string, m: readonly string[]) =>
    [...(callers.get(e) ?? [])].some((u) => {
      const g = grown.get(u);
      return !!g && g.length === m.length + 1 && g.includes(e) && m.every((x) => g.includes(x));
    });
  const hashOf = (k: string) => at.get(k)?.hash ?? '';
  return [...grown]
    .filter(([e, m]) => !wrapped(e, m))
    .map(([entry, members]) => ({
      entry,
      members,
      line: at.get(entry)?.line ?? 0,
      label: '-',
      desc: '-',
      src: 'c' as const,
      hash: flowHash([entry, ...members], hashOf),
    }));
}

const nameRef = (key: string): string => {
  const n = occurrenceOf(key);
  return n > 1 ? `${nameOfKey(key)}~${n}` : nameOfKey(key);
};

function flowLine(f: Flow): string {
  const file = fileOfKey(f.entry);
  const members = f.members.map((m) =>
    fileOfKey(m) === file ? nameRef(m) : `${baseOf(fileOfKey(m))}#${nameRef(m)}`,
  );
  const cols = [f.label, nameRef(f.entry), `${baseOf(file)}:${f.line}`, f.src, f.hash, f.desc];
  return `${[...cols, members.join(' ')].join('\t')}\n`;
}

/** Flow files and their text: `<slug>.tsv` per source directory, split at 32 KB (`~2`). */
export function serializeFlows(flows: readonly Flow[]): Map<string, string> {
  const byDir = new Map<string, Flow[]>();
  for (const f of flows) {
    const dir = dirOf(fileOfKey(f.entry));
    byDir.set(dir, [...(byDir.get(dir) ?? []), f]);
  }
  const out = new Map<string, string>();
  for (const dir of [...byDir.keys()].sort(byCodepoint)) {
    const header = `# dir ${dir}\n`;
    const sorted = (byDir.get(dir) ?? []).sort((a, b) => byCodepoint(a.entry, b.entry));
    const chunks: string[] = [];
    let cur = '';
    for (const line of sorted.map(flowLine)) {
      if (cur !== '' && header.length + cur.length + line.length > MAX_FILE_BYTES) {
        chunks.push(cur);
        cur = '';
      }
      cur += line;
    }
    chunks.push(cur);
    chunks.forEach((c, i) => {
      out.set(`${slugOf(dir)}${i === 0 ? '' : `~${i + 1}`}.tsv`, `${header}${c}`);
    });
  }
  return out;
}

export const flowFileNames = (dir: string): string[] =>
  existsSync(join(dir, FLOWS))
    ? readdirSync(join(dir, FLOWS))
        .filter((n) => n.endsWith('.tsv'))
        .sort(byCodepoint)
    : [];

/** Row key of a name reference (`name[~n]`) in a file. */
function refKey(file: string, ref: string): string {
  const m = /^(.*)~(\d+)$/.exec(ref);
  return `${file}#${m ? m[1] : ref}~${m ? m[2] : 1}`;
}

/** Row key of a member: `name[~n]` in the entry's file, `base#name[~n]` in another file. */
function memberKey(dirPath: string, file: string, raw: string): string {
  const at = raw.indexOf('#');
  if (at <= 0) return refKey(file, raw);
  return refKey(joinPath(dirPath, raw.slice(0, at)), raw.slice(at + 1));
}

function parseFlowLine(raw: string, at: string, dirPath: string, problems: string[]): Flow | null {
  const cols = raw.split('\t');
  if (cols.length !== 7) {
    problems.push(`${at}: ${cols.length} columns, want 7`);
    return null;
  }
  const [label, entryRef, loc, src, hash, desc, members] = cols;
  const colon = loc.lastIndexOf(':');
  const line = Number(loc.slice(colon + 1));
  if (colon < 1 || !Number.isInteger(line) || line < 1) problems.push(`${at}: bad location`);
  if (!(FLOW_SRC as readonly string[]).includes(src)) problems.push(`${at}: bad src ${src}`);
  if (!HEX12.test(hash)) problems.push(`${at}: bad hash`);
  if (desc.length > MAX_DESC) problems.push(`${at}: description over ${MAX_DESC} chars`);
  if (src === 'c' && (label !== '-' || desc !== '-'))
    problems.push(`${at}: composed flow carries label or description`);
  const file = joinPath(dirPath, loc.slice(0, colon));
  return {
    entry: refKey(file, entryRef),
    members: members === '' ? [] : members.split(' ').map((m) => memberKey(dirPath, file, m)),
    line,
    label,
    desc,
    src: src as FlowSrc,
    hash,
  };
}

/** Reads `flows/`; syntax, sort and size problems are collected, never thrown. */
export function readFlows(dir: string): { flows: Flow[]; problems: string[]; bytes: number } {
  const flows: Flow[] = [];
  const problems: string[] = [];
  let bytes = 0;
  for (const name of flowFileNames(dir)) {
    const text = readFileSync(join(dir, FLOWS, name), 'utf8');
    const at = `${FLOWS}/${name}`;
    bytes += Buffer.byteLength(text);
    if (Buffer.byteLength(text) > MAX_FILE_BYTES)
      problems.push(`${at}: over ${MAX_FILE_BYTES} bytes`);
    const lines = text.split('\n');
    if (lines[lines.length - 1] === '') lines.pop();
    const head = /^# dir (.+)$/.exec(lines[0] ?? '');
    if (!head) {
      problems.push(`${at}:1: first line is not "# dir <path>"`);
      continue;
    }
    let prev = '';
    lines.slice(1).forEach((raw, i) => {
      const f = parseFlowLine(raw, `${at}:${i + 2}`, head[1], problems);
      if (!f) return;
      if (prev !== '' && byCodepoint(prev, f.entry) >= 0)
        problems.push(`${at}:${i + 2}: not sorted`);
      prev = f.entry;
      flows.push(f);
    });
  }
  return { flows, problems, bytes };
}

/** Flows whose entry or members are no row of the same directory, or whose hash is stale. */
export function flowProblems(index: Index): string[] {
  const keys = rowKeys(index.rows);
  const hashes = new Map(keys.map((k, i) => [k, index.rows[i].hash]));
  const problems: string[] = [];
  const seen = new Set<string>();
  for (const f of index.flows) {
    const dir = dirOf(fileOfKey(f.entry));
    const bad = [f.entry, ...f.members].filter(
      (k) => !hashes.has(k) || dirOf(fileOfKey(k)) !== dir,
    );
    if (bad.length > 0) problems.push(`flow ${f.entry}: not a row of ${dir}: ${bad.join(' ')}`);
    else if (seen.has(f.entry)) problems.push(`flow ${f.entry}: twice`);
    else if (
      hashed(f.src) &&
      flowHash([f.entry, ...f.members], (k) => hashes.get(k) ?? '') !== f.hash
    )
      problems.push(`flow ${f.entry}: hash does not match its rows`);
    seen.add(f.entry);
  }
  return problems;
}

export interface FlowDiff {
  missing: string[];
  extra: string[];
  changed: string[];
}

/** Stored flows against the flows of the current rows and graph. */
export function diffFlows(stored: readonly Flow[], built: readonly Flow[]): FlowDiff {
  const have = new Map(stored.map((f) => [f.entry, f]));
  const want = new Map(built.map((f) => [f.entry, f]));
  const changed = [...want].filter(([k, w]) => {
    const h = have.get(k);
    return (
      !!h && (h.members.join(' ') !== w.members.join(' ') || (hashed(h.src) && h.hash !== w.hash))
    );
  });
  return {
    missing: [...want.keys()].filter((k) => !have.has(k)),
    extra: [...have.keys()].filter((k) => !want.has(k)),
    changed: changed.map(([k]) => k),
  };
}

export interface CarryReport {
  kept: number;
  added: number;
  lowered: number;
  dropped: number;
}

/** Labels of the old flows on the built ones, by entry mapped through the refresh key map. */
export function carryFlows(
  old: readonly Flow[],
  built: readonly Flow[],
  keyMap: ReadonlyMap<string, string>,
): { flows: Flow[]; report: CarryReport } {
  const prev = new Map<string, Flow>();
  for (const o of old) {
    const k = keyMap.get(o.entry);
    if (k !== undefined) prev.set(k, o);
  }
  const report: CarryReport = { kept: 0, added: 0, lowered: 0, dropped: 0 };
  const flows = built.map((n) => {
    const o = prev.get(n.entry);
    if (!o) {
      report.added += 1;
      return n;
    }
    report.kept += 1;
    if (o.src === 'c') return n;
    const src = (o.hash === n.hash ? o.src.toUpperCase() : o.src.toLowerCase()) as FlowSrc;
    if (hashed(o.src) && !hashed(src)) report.lowered += 1;
    return { ...n, label: o.label, desc: o.desc, src };
  });
  report.dropped = old.length - report.kept;
  return { flows, report };
}

export interface FlowText {
  /** Effective label, `-` when none. */
  label: string;
  desc: string;
  /** FTS `words` column: entry and member symbol words plus member label words. */
  words: string;
  /** FTS `description` column: flow or entry description plus member descriptions. */
  fullDesc: string;
  embed: string;
}

const labelWords = (r: Row): string => splitWords(r.label === '-' ? r.symbol : r.label).join(' ');

/** Search text of a flow; null when the entry is no row. Members that are no row are skipped. */
export function composeFlowText(f: Flow, rowOf: (key: string) => Row | undefined): FlowText | null {
  const entry = rowOf(f.entry);
  if (!entry) return null;
  const label = f.src === 'c' ? entry.label : f.label;
  const desc = f.src === 'c' ? entry.desc : f.desc;
  const members = f.members.flatMap((m) => rowOf(m) ?? []);
  const words = [
    splitWords(entry.symbol).join(' '),
    ...members.map((m) => splitWords(m.symbol).join(' ')),
    ...members.filter((m) => m.label !== '-').map((m) => splitWords(m.label).join(' ')),
  ].join(' ');
  const steps = members.map((m) => `${labelWords(m)}: ${m.desc}`).join('; ');
  const head = splitWords(label === '-' ? entry.symbol : label).join(' ');
  return {
    label,
    desc,
    words,
    fullDesc: [desc, ...members.map((m) => m.desc)].join(' '),
    embed: `${head}: ${desc}. steps: ${steps}`,
  };
}

/** Texts embedded for `dup:find`: symbol rows first, then flows in order. */
export function indexTexts(index: Index): string[] {
  const at = new Map(rowKeys(index.rows).map((k, i) => [k, index.rows[i]]));
  return [
    ...index.rows.map(embedText),
    ...index.flows.flatMap((f) => composeFlowText(f, (k) => at.get(k))?.embed ?? []),
  ];
}

export interface TrimStep {
  dir: string;
  bytes: number;
}

const flowBytes = (flows: readonly Flow[]): number => totalBytes(serializeFlows(flows));

/**
 * Drops composed flows until the index fits the byte cap: test flows, then prod flows of exactly 2
 * members, largest directory first. Returns one step per directory trimmed.
 */
export function trimFlows(index: Index): TrimStep[] {
  const steps: TrimStep[] = [];
  const test = (f: Flow) => classOf(fileOfKey(f.entry)) === 'test';
  const tiers: ((f: Flow) => boolean)[] = [
    (f) => f.src === 'c' && test(f),
    (f) => f.src === 'c' && !test(f) && f.members.length === 2,
  ];
  for (const drop of tiers) {
    const dirs = new Map<string, number>();
    for (const f of index.flows) {
      const d = dirOf(fileOfKey(f.entry));
      dirs.set(d, (dirs.get(d) ?? 0) + (drop(f) ? 1 : 0));
    }
    const order = [...dirs]
      .filter(([, n]) => n > 0)
      .map(([d]) => ({
        d,
        bytes: flowBytes(index.flows.filter((f) => dirOf(fileOfKey(f.entry)) === d)),
      }))
      .sort((a, b) => b.bytes - a.bytes || byCodepoint(a.d, b.d));
    for (const { d, bytes } of order) {
      if (totalBytes(serialize(index)) <= CAP_BYTES) return steps;
      index.flows = index.flows.filter((f) => !(dirOf(fileOfKey(f.entry)) === d && drop(f)));
      const left = flowBytes(index.flows.filter((f) => dirOf(fileOfKey(f.entry)) === d));
      steps.push({ dir: d, bytes: bytes - left });
    }
  }
  return steps;
}
