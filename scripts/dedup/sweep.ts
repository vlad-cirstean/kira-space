#!/usr/bin/env bun
/**
 * Map-based duplicate sweep: deterministic candidate clusters from the capability index (labels,
 * behaviour embeddings, committed signals), ranked; later steps adjudicate them one Opus agent at
 * a time under a fresh-token cap.
 *   bun run dup:sweep --clusters      writes testdata/sweep/clusters.json
 *   bun run dup:sweep --recall        writes testdata/sweep/recall.json, checks the recall bars
 * `--dir <index dir>` points at another index (scratch runs).
 */
import type { Database } from 'bun:sqlite';
import { createHash } from 'node:crypto';
import { cpus } from 'node:os';
import { resolve } from 'node:path';
import { parseArgs } from 'node:util';
import { isMainThread, parentPort, Worker, workerData } from 'node:worker_threads';
import { readSignals } from './candidates';
import {
  baseOf,
  defaultDir,
  dirOf,
  embedText,
  indexSha,
  type Row,
  readIndex,
  readLines,
  rowKeys,
} from './capindex';
import { dataPath, ROOT, readJson, writeJson } from './config';
import { GO_TEST_FUNC } from './mapper';
import type { Candidate, SignalMember, SignalRecord } from './schema';
import { openIndex } from './skeleton';
import { installReady, loadVectors, textHash } from './vectors';

export type Src = 'L' | 'V' | 'X' | 'E' | 'S';
export type Cls = 'prod' | 'test';

/** Edge source bits, in the order printed (`L,X,S`). */
const BIT: Record<Src, number> = { L: 1, V: 2, X: 4, E: 8, S: 16 };
const SRC_LIST: Src[] = ['L', 'V', 'X', 'E', 'S'];

export const CONFIG = {
  cosL: 0.78,
  cosV: 0.8,
  cosX: 0.9,
  cosE: 0.95,
  /** Test helper joins a prod row at this cosine or more. */
  cosHelper: 0.9,
  variantMax: 40,
  maxMembers: 10,
  maxFlows: 4,
  splitLevels: [0.85, 0.88, 0.9, 0.92, 0.94, 0.96],
  flowCos: 0.95,
  thinLines: 3,
  sharedDirs: 3,
  valueLineCap: 60,
  sameNameFactor: 0.5,
  cloneFactor: 1.25,
  /** Pairs below this cosine never become an edge. */
  pairFloor: 0.78,
};

const TEST_PATH =
  /(?:_test\.go|\.spec\.ts|\.test\.ts|\.shot\.ts)$|tests\/|testsupport|e2e|fixtures?\//;
export const classOfFile = (file: string): Cls => (TEST_PATH.test(file) ? 'test' : 'prod');

export const SWEEP_DIR = process.env.DEDUP_SWEEP ?? dataPath(ROOT, 'sweep');
export const CLUSTERS = `${SWEEP_DIR}/clusters.json`;
export const RECALL = `${SWEEP_DIR}/recall.json`;

// -- pure rules ----------------------------------------------------------------------------------

/** What an edge rule reads of a row. */
export interface Facts {
  cls: Cls;
  /** Test entry: label verb `assert` or a Go `Test|Benchmark|Fuzz|Example` function. */
  entry: boolean;
  lines: number;
  /** At most `thinLines` body lines and calls another row. */
  thin: boolean;
}

export type Drop = 'class' | 'caller' | 'thin';

/** Why an edge between rows a and b drops; null when it stays. `related`: one calls the other. */
export function edgeDrop(a: Facts, b: Facts, cos: number, related: boolean): Drop | null {
  if (a.cls !== b.cls) {
    const test = a.cls === 'test' ? a : b;
    const prod = a.cls === 'test' ? b : a;
    if (test.entry || prod.entry || cos < CONFIG.cosHelper) return 'class';
  }
  if (related) return 'caller';
  if (a.thin || b.thin) return 'thin';
  return null;
}

export interface SplitEdge {
  a: number;
  b: number;
  cos: number;
  /** An `S` edge: holds at every split level. */
  hold: boolean;
}

/** Connected components of `members` over `edges`, members in input order per component. */
export function components(members: readonly number[], edges: readonly SplitEdge[]): number[][] {
  const parent = new Map(members.map((m) => [m, m]));
  const find = (x: number): number => {
    let r = x;
    while (parent.get(r) !== r) r = parent.get(r) as number;
    let c = x;
    while (parent.get(c) !== r) {
      const n = parent.get(c) as number;
      parent.set(c, r);
      c = n;
    }
    return r;
  };
  for (const e of edges) {
    if (!parent.has(e.a) || !parent.has(e.b)) continue;
    const ra = find(e.a);
    const rb = find(e.b);
    if (ra !== rb) parent.set(Math.max(ra, rb), Math.min(ra, rb));
  }
  const groups = new Map<number, number[]>();
  for (const m of members) {
    const r = find(m);
    groups.set(r, [...(groups.get(r) ?? []), m]);
  }
  return [...groups.values()];
}

/**
 * Components over the kept edges; one over `cap` members splits by components at each cosine level
 * in turn (an `S` edge always holds), recursively. Singletons drop. Past the last level the `cap`
 * longest members stay.
 */
export function splitMembers(
  members: readonly number[],
  edges: readonly SplitEdge[],
  lines: (m: number) => number,
  cap: number = CONFIG.maxMembers,
  from = 0,
): number[][] {
  if (members.length <= cap) return [[...members]];
  const set = new Set(members);
  const own = edges.filter((e) => set.has(e.a) && set.has(e.b));
  for (let l = from; l < CONFIG.splitLevels.length; l++) {
    const level = CONFIG.splitLevels[l];
    const comps = components(
      members,
      own.filter((e) => e.hold || e.cos >= level),
    );
    if (comps.length === 1) continue;
    return comps
      .filter((c) => c.length >= 2)
      .flatMap((c) => splitMembers(c, own, lines, cap, l + 1));
  }
  return [[...members].sort((a, b) => lines(b) - lines(a) || a - b).slice(0, cap)];
}

export const sha8 = (keys: readonly string[]): string =>
  createHash('sha1')
    .update([...keys].sort().join('\n'))
    .digest('hex')
    .slice(0, 8);

/** Cluster id: prefix plus 8 hex of sha1 over the sorted member keys (as `candidateId`). */
export const clusterId = (prefix: 'S' | 'F', keys: readonly string[]): string =>
  `${prefix}-${sha8(keys)}`;

/** Removable estimate: member lines minus the longest (`candidates.ts` `estimate`). */
export const estimateOf = (lines: readonly number[]): number =>
  lines.reduce((a, n) => a + n, 0) - Math.max(0, ...lines);

export interface RankInput {
  lines: readonly number[];
  coh: number;
  sameName: boolean;
  clone: boolean;
}

/** Ranking value: capped removable estimate times cohesion to the 4th power, with the factors. */
export function rankValue(r: RankInput): number {
  const capped = r.lines.map((n) => Math.min(n, CONFIG.valueLineCap));
  const base = (capped.reduce((a, n) => a + n, 0) - Math.max(0, ...capped)) * r.coh ** 4;
  return base * (r.sameName ? CONFIG.sameNameFactor : 1) * (r.clone ? CONFIG.cloneFactor : 1);
}

export interface RowSpan {
  idx: number;
  symbol: string;
  line: number;
  end: number;
}

export interface Span {
  file: string;
  start: number;
  end: number;
  symbol?: string;
}

/**
 * Row of a span: the row of that symbol nearest the start line; else the innermost row containing
 * the span; else the row with the largest overlap (`candidates.ts` `resolveMember`, one row).
 */
export function resolveSpan(
  byFile: ReadonlyMap<string, readonly RowSpan[]>,
  m: Span,
): number | null {
  const rows = byFile.get(m.file) ?? [];
  const named = rows
    .filter((r) => m.symbol !== undefined && r.symbol === m.symbol)
    .sort((a, b) => Math.abs(a.line - m.start) - Math.abs(b.line - m.start) || a.idx - b.idx);
  if (named.length > 0) return named[0].idx;
  const inside = rows
    .filter((r) => r.line <= m.start && r.end >= m.end)
    .sort((a, b) => a.end - a.line - (b.end - b.line) || a.idx - b.idx);
  if (inside.length > 0) return inside[0].idx;
  const overlap = (r: RowSpan) => Math.min(r.end, m.end) - Math.max(r.line, m.start) + 1;
  const best = rows
    .filter((r) => overlap(r) > 0)
    .sort((a, b) => overlap(b) - overlap(a) || a.idx - b.idx);
  return best.length > 0 ? best[0].idx : null;
}

/** A cluster holds a candidate when it has at least two of the candidate's member keys. */
export const holds = (cluster: ReadonlySet<string>, keys: readonly string[]): boolean =>
  keys.filter((k) => cluster.has(k)).length >= 2;

/** Candidate a sweep cluster merges into: most shared keys (at least 2), then higher priority. */
export function matchCandidate(
  merge: readonly string[],
  candidates: readonly { id: string; keys: readonly string[]; priority: number }[],
): string | null {
  const set = new Set(merge);
  const hits = candidates
    .map((c) => ({ ...c, n: c.keys.filter((k) => set.has(k)).length }))
    .filter((c) => c.n >= 2)
    .sort((a, b) => b.priority - a.priority || b.n - a.n || (a.id < b.id ? -1 : 1));
  return hits[0]?.id ?? null;
}

// -- all-pairs cosine ----------------------------------------------------------------------------

export interface Pairs {
  i: Int32Array;
  j: Int32Array;
  c: Float32Array;
}

const BLOCK = 16;

/** Pairs (i < j) of rows in blocks `[from, to)` with a dot product of at least `min`. */
function scanBlocks(m: Float32Array, n: number, d: number, blocks: readonly number[], min: number) {
  const i: number[] = [];
  const j: number[] = [];
  const c: number[] = [];
  for (const b of blocks) {
    const lo = b * BLOCK;
    const hi = Math.min(lo + BLOCK, n);
    for (let y = lo + 1; y < n; y++) {
      const oy = y * d;
      for (let x = lo; x < Math.min(hi, y); x++) {
        const ox = x * d;
        let s0 = 0;
        let s1 = 0;
        let s2 = 0;
        let s3 = 0;
        for (let k = 0; k < d; k += 4) {
          s0 += m[ox + k] * m[oy + k];
          s1 += m[ox + k + 1] * m[oy + k + 1];
          s2 += m[ox + k + 2] * m[oy + k + 2];
          s3 += m[ox + k + 3] * m[oy + k + 3];
        }
        const s = s0 + s1 + s2 + s3;
        if (s >= min) {
          i.push(x);
          j.push(y);
          c.push(s);
        }
      }
    }
  }
  return { i, j, c };
}

interface ScanJob {
  sweepScan: true;
  buf: SharedArrayBuffer;
  n: number;
  d: number;
  blocks: number[];
  min: number;
}

if (!isMainThread && (workerData as ScanJob | null)?.sweepScan) {
  const job = workerData as ScanJob;
  parentPort?.postMessage(scanBlocks(new Float32Array(job.buf), job.n, job.d, job.blocks, job.min));
}

/** All pairs of the `n` unit vectors in `m` (row-major, `d` dims) at or above `min`, sorted. */
export async function allPairs(
  m: Float32Array,
  n: number,
  d: number,
  min: number,
  threads: number = Math.max(1, Math.min(4, cpus().length)),
): Promise<Pairs> {
  const nBlocks = Math.ceil(n / BLOCK);
  const parts: { i: number[]; j: number[]; c: number[] }[] = [];
  if (threads <= 1 || n < 2_000) {
    parts.push(
      scanBlocks(
        m,
        n,
        d,
        Array.from({ length: nBlocks }, (_, b) => b),
        min,
      ),
    );
  } else {
    const shared = new SharedArrayBuffer(m.byteLength);
    new Float32Array(shared).set(m);
    const jobs = Array.from({ length: threads }, (_, w) => ({
      sweepScan: true as const,
      buf: shared,
      n,
      d,
      min,
      blocks: Array.from({ length: nBlocks }, (_, b) => b).filter((b) => b % threads === w),
    }));
    const results = await Promise.all(
      jobs.map(
        (workerJob) =>
          new Promise<{ i: number[]; j: number[]; c: number[] }>((ok, fail) => {
            const w = new Worker(import.meta.path, { workerData: workerJob });
            w.once('message', (r) => {
              ok(r);
              void w.terminate();
            });
            w.once('error', fail);
          }),
      ),
    );
    parts.push(...results);
  }
  const total = parts.reduce((a, p) => a + p.i.length, 0);
  const order = new Int32Array(total).map((_, k) => k);
  const flat = {
    i: Int32Array.from(parts.flatMap((p) => p.i)),
    j: Int32Array.from(parts.flatMap((p) => p.j)),
    c: Float32Array.from(parts.flatMap((p) => p.c)),
  };
  order.sort((p, q) => flat.i[p] - flat.i[q] || flat.j[p] - flat.j[q]);
  return {
    i: flat.i.map((_, k) => flat.i[order[k]]),
    j: flat.j.map((_, k) => flat.j[order[k]]),
    c: flat.c.map((_, k) => flat.c[order[k]]),
  };
}

// -- context -------------------------------------------------------------------------------------

export interface Ctx {
  dir: string;
  sha: string;
  rows: Row[];
  keys: string[];
  at: Map<string, number>;
  flows: { entry: number; members: number[] }[];
  /** Per row: body lines (0 when the row maps to no CodeGraph node), last line. */
  size: number[];
  end: number[];
  /** Rows a row calls or references, and rows that call or reference it. */
  callees: Set<number>[];
  callers: Set<number>[];
  /** First call line of caller to callee, keyed `caller * n + callee`. */
  callLine: Map<number, number>;
  vec: (Float32Array | null)[];
  facts: Facts[];
  shared: boolean[];
}

export const voOf = (label: string): string => label.split('.').slice(0, 2).join('.');
export const variantOf = (label: string): string => label.split('.')[2] ?? '';

interface NodeRow {
  id: string;
  file_path: string;
  name: string;
  start_line: number;
  end_line: number;
}

/** Rows' CodeGraph facts: body span and the `calls` and `references` edges between mapped rows. */
function loadGraphFacts(rows: readonly Row[], db: Database) {
  const at = new Map(rows.map((r, i) => [`${r.file}\0${r.symbol}\0${r.line}`, i]));
  const idRow = new Map<string, number>();
  const size = rows.map(() => 0);
  const end = rows.map((r) => r.line);
  for (const nd of db
    .query('select id, file_path, name, start_line, end_line from nodes')
    .all() as NodeRow[]) {
    const i = at.get(`${nd.file_path}\0${nd.name.replace(/\s+/g, ' ')}\0${nd.start_line}`);
    if (i === undefined) continue;
    idRow.set(nd.id, i);
    size[i] = nd.end_line - nd.start_line + 1;
    end[i] = nd.end_line;
  }
  const callees = rows.map(() => new Set<number>());
  const callers = rows.map(() => new Set<number>());
  const callLine = new Map<number, number>();
  const edges = db
    .query("select source s, target t, line l from edges where kind in ('calls', 'references')")
    .all() as { s: string; t: string; l: number | null }[];
  for (const e of edges) {
    const a = idRow.get(e.s);
    const b = idRow.get(e.t);
    if (a === undefined || b === undefined || a === b) continue;
    callees[a].add(b);
    callers[b].add(a);
    const k = a * rows.length + b;
    callLine.set(k, Math.min(callLine.get(k) ?? Number.POSITIVE_INFINITY, e.l ?? 0));
  }
  return { size, end, callees, callers, callLine };
}

const norm = (v: Float32Array): Float32Array => {
  let s = 0;
  for (const x of v) s += x * x;
  const r = Math.sqrt(s) || 1;
  return v.map((x) => x / r);
};

export function buildCtx(dir: string, tree: string = ROOT): Ctx {
  const { index } = readIndex(dir);
  const rows = index.rows;
  const keys = rowKeys(rows);
  if (!installReady()) throw new Error('vectors: run bun run dup:vectors');
  const have = loadVectors();
  const vec = rows.map((r) => {
    const v = have.get(textHash(embedText(r)));
    return v ? norm(v) : null;
  });
  const missing = vec.filter((v) => v === null).length;
  if (missing > 0)
    throw new Error(`vectors: ${missing} rows without a vector; run bun run dup:vectors`);
  const db = openIndex(`${tree}/.codegraph/codegraph.db`, { strict: true });
  const g = loadGraphFacts(rows, db);
  db.close();
  const at = new Map(keys.map((k, i) => [k, i]));
  const facts: Facts[] = rows.map((r, i) => ({
    cls: classOfFile(r.file),
    entry:
      voOf(r.label).startsWith('assert.') ||
      (r.file.endsWith('_test.go') && GO_TEST_FUNC.test(r.symbol)),
    lines: g.size[i],
    thin: g.size[i] > 0 && g.size[i] <= CONFIG.thinLines && g.callees[i].size > 0,
  }));
  const shared = rows.map(
    (_, i) => new Set([...g.callers[i]].map((c) => dirOf(rows[c].file))).size >= CONFIG.sharedDirs,
  );
  return {
    dir,
    sha: indexSha(dir),
    rows,
    keys,
    at,
    flows: index.flows.flatMap((f) => {
      const entry = at.get(f.entry);
      return entry === undefined
        ? []
        : [{ entry, members: f.members.flatMap((m) => at.get(m) ?? []) }];
    }),
    ...g,
    vec,
    facts,
    shared,
  };
}

/** Cosine of two rows (unit vectors). */
export function cosOf(ctx: Ctx, a: number, b: number): number {
  const x = ctx.vec[a] as Float32Array;
  const y = ctx.vec[b] as Float32Array;
  let s = 0;
  for (let k = 0; k < x.length; k++) s += x[k] * y[k];
  return s;
}

// -- edges ---------------------------------------------------------------------------------------

export interface EdgeSet {
  /** Edge `a < b` keyed `a * n + b`: cosine and source bits. */
  edges: Map<number, { a: number; b: number; cos: number; bits: number }>;
  dropped: Record<Drop, number>;
  signals: { groups: number; mapped: number; gone: number };
}

/** Rows of each file with their spans, for `resolveSpan`. */
function rowsByFile(ctx: Ctx): Map<string, RowSpan[]> {
  const byFile = new Map<string, RowSpan[]>();
  for (const [idx, r] of ctx.rows.entries())
    byFile.set(r.file, [
      ...(byFile.get(r.file) ?? []),
      { idx, symbol: r.symbol, line: r.line, end: ctx.end[idx] },
    ]);
  return byFile;
}

const SIGNAL_SOURCE = /^(jscpd|dupl|codegraph(:.*)?)$/;

/** Rows each committed clone group maps to; members of files gone or renamed drop. */
function signalGroups(ctx: Ctx): { groups: number[][]; gone: number; mapped: number } {
  const byFile = rowsByFile(ctx);
  let gone = 0;
  let mapped = 0;
  const groups: number[][] = [];
  for (const s of readSignals(ROOT).filter((x: SignalRecord) => SIGNAL_SOURCE.test(x.source))) {
    const rows = new Set<number>();
    for (const m of s.members as SignalMember[]) {
      const idx = resolveSpan(byFile, {
        file: m.file,
        start: m.start,
        end: m.end,
        symbol: m.symbol,
      });
      if (idx === null || ctx.facts[idx].lines === 0) gone += 1;
      else {
        mapped += 1;
        rows.add(idx);
      }
    }
    if (rows.size >= 2) groups.push([...rows].sort((a, b) => a - b));
  }
  return { groups, gone, mapped };
}

/** Edge source bits the label rules give a pair (`L`, `V`, `X`, `E`); 0 when none. */
export function sourceBits(
  a: Pick<Row, 'file' | 'label'>,
  b: Pick<Row, 'file' | 'label'>,
  cos: number,
  variantSize: (variant: string) => number,
): number {
  const sameDir = dirOf(a.file) === dirOf(b.file);
  const sameVo = a.label !== '-' && b.label !== '-' && voOf(a.label) === voOf(b.label);
  const v = variantOf(a.label);
  let bits = 0;
  if (sameVo && sameDir && cos >= CONFIG.cosL) bits |= BIT.L;
  if (
    v !== '' &&
    v === variantOf(b.label) &&
    variantSize(v) <= CONFIG.variantMax &&
    sameDir &&
    cos >= CONFIG.cosV
  )
    bits |= BIT.V;
  if (sameVo && !sameDir && cos >= CONFIG.cosX) bits |= BIT.X;
  if (a.file !== b.file && cos >= CONFIG.cosE) bits |= BIT.E;
  return bits;
}

/** Edges of the five sources over the mapped rows, after the edge rules. */
export function buildEdges(ctx: Ctx, ids: Int32Array, pairs: Pairs, withSignals: boolean): EdgeSet {
  const n = ctx.rows.length;
  const variantRows = new Map<string, number>();
  for (const r of ctx.rows) {
    const v = variantOf(r.label);
    if (r.label !== '-' && v !== '') variantRows.set(v, (variantRows.get(v) ?? 0) + 1);
  }
  const dropped: Record<Drop, number> = { class: 0, caller: 0, thin: 0 };
  const edges: EdgeSet['edges'] = new Map();
  const add = (a: number, b: number, cos: number, bits: number) => {
    const [x, y] = a < b ? [a, b] : [b, a];
    const key = x * n + y;
    const prior = edges.get(key);
    if (prior) prior.bits |= bits;
    else edges.set(key, { a: x, b: y, cos, bits });
  };
  const keep = (a: number, b: number, cos: number, bits: number) => {
    const why = edgeDrop(
      ctx.facts[a],
      ctx.facts[b],
      cos,
      ctx.callees[a].has(b) || ctx.callees[b].has(a),
    );
    if (why) dropped[why] += 1;
    else add(a, b, cos, bits);
  };
  for (let p = 0; p < pairs.i.length; p++) {
    const a = ids[pairs.i[p]];
    const b = ids[pairs.j[p]];
    const cos = pairs.c[p];
    const bits = sourceBits(ctx.rows[a], ctx.rows[b], cos, (v) => variantRows.get(v) ?? 0);
    if (bits !== 0) keep(a, b, cos, bits);
  }
  const sig = { groups: 0, mapped: 0, gone: 0 };
  if (withSignals) {
    const g = signalGroups(ctx);
    sig.groups = g.groups.length;
    sig.mapped = g.mapped;
    sig.gone = g.gone;
    for (const rows of g.groups)
      for (let x = 0; x < rows.length; x++)
        for (let y = x + 1; y < rows.length; y++)
          keep(rows[x], rows[y], cosOf(ctx, rows[x], rows[y]), BIT.S);
  }
  return { edges, dropped, signals: sig };
}

// -- clusters ------------------------------------------------------------------------------------

export interface Cluster {
  id: string;
  kind: 'symbol' | 'flow';
  /** Row keys by body lines desc; entry keys for a flow cluster. */
  members: string[];
  sources: string[];
  coh: number;
  est: number;
  value: number;
  rank: number;
  class: 'prod' | 'test' | 'mixed';
  cardBytes: number;
}

interface RawCluster {
  kind: 'symbol' | 'flow';
  rows: number[];
  bits: number;
  coh: number;
  lines: number[];
  sameName: boolean;
}

const meanCos = (vecs: readonly Float32Array[]): number => {
  let s = 0;
  let k = 0;
  for (let x = 0; x < vecs.length; x++)
    for (let y = x + 1; y < vecs.length; y++) {
      let d = 0;
      for (let q = 0; q < vecs[x].length; q++) d += vecs[x][q] * vecs[y][q];
      s += d;
      k += 1;
    }
  return k === 0 ? 0 : s / k;
};

/**
 * Member groups of the edges: components split to at most 10 members. A group whose members are
 * all `shared` (generics already reused) drops; one shared member alone keeps its group.
 */
export function partition(
  edges: readonly SplitEdge[],
  lines: (m: number) => number,
  shared: (m: number) => boolean,
): { groups: number[][]; sharedDropped: number } {
  const nodes = [...new Set(edges.flatMap((e) => [e.a, e.b]))].sort((a, b) => a - b);
  const groups: number[][] = [];
  let sharedDropped = 0;
  for (const comp of components(nodes, edges)) {
    if (comp.length < 2) continue;
    for (const members of splitMembers(comp, edges, lines)) {
      if (members.every(shared)) sharedDropped += 1;
      else groups.push([...members].sort((a, b) => lines(b) - lines(a) || a - b));
    }
  }
  return { groups, sharedDropped };
}

/** Symbol clusters of the kept edges. */
export function symbolClusters(
  ctx: Ctx,
  es: EdgeSet,
): { raw: RawCluster[]; sharedDropped: number } {
  const all = [...es.edges.values()];
  const splitEdges: SplitEdge[] = all.map((e) => ({
    a: e.a,
    b: e.b,
    cos: e.cos,
    hold: (e.bits & BIT.S) !== 0,
  }));
  const { groups, sharedDropped } = partition(
    splitEdges,
    (m) => ctx.facts[m].lines,
    (m) => ctx.shared[m],
  );
  const raw = groups.map((ordered): RawCluster => {
    const set = new Set(ordered);
    let bits = 0;
    for (const e of all) if (set.has(e.a) && set.has(e.b)) bits |= e.bits;
    const dirs = new Set(ordered.map((m) => dirOf(ctx.rows[m].file)));
    const names = new Set(ordered.map((m) => ctx.rows[m].symbol));
    return {
      kind: 'symbol',
      rows: ordered,
      bits,
      coh: meanCos(ordered.map((m) => ctx.vec[m] as Float32Array)),
      lines: ordered.map((m) => ctx.facts[m].lines),
      sameName: names.size === 1 && dirs.size >= 2,
    };
  });
  return { raw, sharedDropped };
}

/** Flow vector: normalised sum of the entry and member row vectors. */
function flowVector(ctx: Ctx, f: { entry: number; members: number[] }): Float32Array {
  const sum = new Float32Array(384);
  for (const r of [f.entry, ...f.members]) {
    const v = ctx.vec[r];
    if (v) for (let k = 0; k < sum.length; k++) sum[k] += v[k];
  }
  return norm(sum);
}

/** Flow clusters: near-identical flows in different entry files, equal class, sharing no member. */
export async function flowClusters(
  ctx: Ctx,
  symbolOf: ReadonlyMap<number, string>,
): Promise<RawCluster[]> {
  const flows = ctx.flows.filter((f) => ctx.facts[f.entry].lines > 0);
  const d = 384;
  const m = new Float32Array(flows.length * d);
  for (const [i, f] of flows.entries()) m.set(flowVector(ctx, f), i * d);
  const pairs = await allPairs(m, flows.length, d, CONFIG.flowCos, 1);
  const own = flows.map((f) => new Set([f.entry, ...f.members]));
  const edges: SplitEdge[] = [];
  for (let p = 0; p < pairs.i.length; p++) {
    const a = flows[pairs.i[p]];
    const b = flows[pairs.j[p]];
    const same =
      symbolOf.get(a.entry) !== undefined && symbolOf.get(a.entry) === symbolOf.get(b.entry);
    if (
      ctx.rows[a.entry].file === ctx.rows[b.entry].file ||
      ctx.facts[a.entry].cls !== ctx.facts[b.entry].cls ||
      same ||
      [...own[pairs.i[p]]].some((k) => own[pairs.j[p]].has(k))
    )
      continue;
    edges.push({ a: pairs.i[p], b: pairs.j[p], cos: pairs.c[p], hold: false });
  }
  const lines = (i: number) =>
    ctx.facts[flows[i].entry].lines + flows[i].members.reduce((s, k) => s + ctx.facts[k].lines, 0);
  const nodes = [...new Set(edges.flatMap((e) => [e.a, e.b]))].sort((a, b) => a - b);
  const raw: RawCluster[] = [];
  for (const comp of components(nodes, edges)) {
    if (comp.length < 2) continue;
    for (const members of splitMembers(comp, edges, lines, CONFIG.maxFlows)) {
      const ordered = [...members].sort((a, b) => lines(b) - lines(a) || a - b);
      raw.push({
        kind: 'flow',
        rows: ordered.map((i) => flows[i].entry),
        bits: 0,
        coh: meanCos(ordered.map((i) => flowVector(ctx, flows[i]))),
        lines: ordered.map(lines),
        sameName: false,
      });
    }
  }
  return raw;
}

const classOfRows = (ctx: Ctx, rows: readonly number[]): Cluster['class'] => {
  const c = new Set(rows.map((r) => ctx.facts[r].cls));
  return c.size > 1 ? 'mixed' : c.has('test') ? 'test' : 'prod';
};

/** Clusters ranked by value, then more members, then id. The caller adds card bytes. */
export function rankClusters(ctx: Ctx, raw: readonly RawCluster[]): Cluster[] {
  const out = raw.map((r) => {
    const members = r.rows.map((i) => ctx.keys[i]);
    const value = rankValue({
      lines: r.lines,
      coh: r.coh,
      sameName: r.sameName,
      clone: (r.bits & BIT.S) !== 0,
    });
    return {
      id: clusterId(r.kind === 'flow' ? 'F' : 'S', members),
      kind: r.kind,
      members,
      sources: r.kind === 'flow' ? ['F'] : SRC_LIST.filter((s) => (r.bits & BIT[s]) !== 0),
      coh: Math.round(r.coh * 10000) / 10000,
      est: estimateOf(r.lines),
      value: Math.round(value * 100) / 100,
      rank: 0,
      class: classOfRows(ctx, r.rows),
      cardBytes: 0,
    } satisfies Cluster;
  });
  out.sort(
    (a, b) => b.value - a.value || b.members.length - a.members.length || (a.id < b.id ? -1 : 1),
  );
  return out.map((c, i) => ({ ...c, rank: i + 1 }));
}

// -- cards ---------------------------------------------------------------------------------------

const BODY_MAX = 40;
const BODY_HEAD = 30;
const BODY_TAIL = 8;
const LINE_CHARS = 200;
const SHOWN_CALLERS = 2;

const fenceOf = (file: string): string =>
  /\.go$/.test(file) ? 'go' : /\.vue$/.test(file) ? 'vue' : /\.ts$/.test(file) ? 'ts' : '';

/** Body of a row; over 40 lines: the first 30, the count elided, the last 8. */
export function bodyText(lines: readonly string[], from: number, to: number): string {
  const body = lines.slice(from - 1, to).map((l) => l.trimEnd().slice(0, LINE_CHARS));
  if (body.length <= BODY_MAX) return body.join('\n');
  const cut = body.length - BODY_HEAD - BODY_TAIL;
  return [
    ...body.slice(0, BODY_HEAD),
    `\u2026 ${cut} lines elided`,
    ...body.slice(-BODY_TAIL),
  ].join('\n');
}

export type SourceLines = (file: string) => string[];

function callersText(ctx: Ctx, i: number): string {
  const callers = [...ctx.callers[i]].sort((a, b) => a - b);
  if (callers.length === 0) return 'callers 0';
  const files = new Set(callers.map((c) => ctx.rows[c].file)).size;
  const shown = callers.slice(0, SHOWN_CALLERS).map((c) => {
    const line = ctx.callLine.get(c * ctx.rows.length + i) ?? ctx.rows[c].line;
    return `${baseOf(ctx.rows[c].file)}:${line} ${ctx.rows[c].symbol}`;
  });
  const more = callers.length > SHOWN_CALLERS ? ` (+${callers.length - SHOWN_CALLERS})` : '';
  return `callers ${callers.length} in ${files} files: ${shown.join('; ')}${more}`;
}

const sigOf = (ctx: Ctx, i: number, lines: SourceLines): string =>
  (lines(ctx.rows[i].file)[ctx.rows[i].line - 1] ?? '').trim().slice(0, LINE_CHARS);

function headerOf(ctx: Ctx, n: number, i: number, tag: string): string {
  const r = ctx.rows[i];
  const shared = ctx.shared[i] ? ' shared' : '';
  return `### ${tag}${n} ${r.file}:${r.line}-${ctx.end[i]} ${r.symbol} [${r.label}] ${ctx.facts[i].cls}${shared}`;
}

/** One member block: header, behaviour line, signature, callers, body. */
function memberCard(ctx: Ctx, n: number, i: number, lines: SourceLines, tag = 'm'): string {
  const r = ctx.rows[i];
  const src = lines(r.file);
  return [
    headerOf(ctx, n, i, tag),
    `desc: ${r.desc}`,
    `sig: ${sigOf(ctx, i, lines)}`,
    callersText(ctx, i),
    `\`\`\`${fenceOf(r.file)}`,
    bodyText(src, r.line, ctx.end[i]),
    '```',
  ].join('\n');
}

/** One line per flow member: key, label, behaviour, signature; no body. */
function stepLine(ctx: Ctx, k: number, lines: SourceLines): string {
  const r = ctx.rows[k];
  return `- ${ctx.keys[k]} [${r.label}] ${r.desc} | ${sigOf(ctx, k, lines)}`;
}

/** Card of a cluster, rendered from the index and the source on disk. */
export function renderCluster(ctx: Ctx, c: Cluster, lines: SourceLines): string {
  const rows = c.members.map((k) => ctx.at.get(k) as number);
  const files = new Set(rows.map((i) => ctx.rows[i].file)).size;
  const head = `## ${c.id}  rank ${c.rank}  members ${rows.length}  files ${files}  est ${c.est}  sources ${c.sources.join(',')}  coh ${c.coh.toFixed(2)}`;
  if (c.kind === 'symbol')
    return [head, ...rows.map((i, n) => memberCard(ctx, n + 1, i, lines))].join('\n');
  const flowOf = new Map(ctx.flows.map((f) => [f.entry, f]));
  return [
    head,
    ...rows.flatMap((i, n) => [
      memberCard(ctx, n + 1, i, lines, 'f'),
      ...(flowOf.get(i)?.members ?? []).map((k) => stepLine(ctx, k, lines)),
    ]),
  ].join('\n');
}

/** Bytes a cluster adds to a cards file (card plus the blank line between cards). */
export const cardSize = (card: string): number => Buffer.byteLength(card) + 2;

/** Source reader with a per-file cache. */
export function sourceReader(tree: string = ROOT): SourceLines {
  const cache = new Map<string, string[]>();
  return (file) => {
    if (!cache.has(file)) cache.set(file, readLines(tree, file));
    return cache.get(file) as string[];
  };
}

// -- ledger candidates and recall ---------------------------------------------------------------

export interface P807Entry {
  id: string;
  /** Row keys the members resolve to. */
  keys: string[];
  unresolved: string[];
  confirmed: boolean;
}

interface LedgerRow {
  candidate: string;
  decision: string | null;
  netLoc: number;
  refute: { outcome: string } | null;
}

const CONFIRMED = new Set(['merge', 'merge-partial', 'delete', 'use-library']);

export const isActionable = (e: Pick<LedgerRow, 'decision' | 'netLoc' | 'refute'>): boolean =>
  e.decision !== null &&
  CONFIRMED.has(e.decision) &&
  e.netLoc > 0 &&
  e.refute?.outcome !== 'refuted';

/** Ledger candidates with their members resolved to current row keys. */
export function p807Entries(ctx: Ctx): P807Entry[] {
  const cands = readJson<{ candidates: Candidate[] }>(dataPath(ROOT, 'candidates.json')).candidates;
  const ledger = new Map(
    readJson<{ entries: LedgerRow[] }>(dataPath(ROOT, 'ledger.json')).entries.map((e) => [
      e.candidate,
      e,
    ]),
  );
  const byFile = rowsByFile(ctx);
  return cands.map((c) => {
    const keys: string[] = [];
    const unresolved: string[] = [];
    for (const m of c.members) {
      const symbol = m.id.slice(m.id.indexOf('#') + 1, m.id.lastIndexOf('@'));
      const idx = resolveSpan(byFile, { file: m.file, start: m.line, end: m.end, symbol });
      if (idx === null) unresolved.push(m.id);
      else if (!keys.includes(ctx.keys[idx])) keys.push(ctx.keys[idx]);
    }
    const l = ledger.get(c.id);
    return { id: c.id, keys, unresolved, confirmed: l ? isActionable(l) : false };
  });
}

export interface RecallFigures {
  confirmed: number;
  confirmedHit: number;
  rejected: number;
  rejectedHit: number;
  /** Per candidate: ids of clusters that hold at least two of its members. */
  hits: Record<string, string[]>;
}

export function recallOf(
  entries: readonly P807Entry[],
  clusters: readonly Cluster[],
): RecallFigures {
  const sets = clusters
    .filter((c) => c.kind === 'symbol')
    .map((c) => ({ id: c.id, keys: new Set(c.members) }));
  const hits: Record<string, string[]> = {};
  for (const e of entries) hits[e.id] = sets.filter((s) => holds(s.keys, e.keys)).map((s) => s.id);
  const conf = entries.filter((e) => e.confirmed);
  const rej = entries.filter((e) => !e.confirmed);
  return {
    confirmed: conf.length,
    confirmedHit: conf.filter((e) => hits[e.id].length > 0).length,
    rejected: rej.length,
    rejectedHit: rej.filter((e) => hits[e.id].length > 0).length,
    hits,
  };
}

// -- driver --------------------------------------------------------------------------------------

export interface Built {
  ctx: Ctx;
  clusters: Cluster[];
  stats: Record<string, unknown>;
}

function historyOf(clusters: readonly Cluster[]): Record<string, number> {
  const h: Record<string, number> = {};
  for (const c of clusters.filter((x) => x.kind === 'symbol'))
    h[c.members.length] = (h[c.members.length] ?? 0) + 1;
  return h;
}

/** Pair scan over the mapped rows, shared by the cluster builds of one run. */
export async function scanPairs(
  ctx: Ctx,
): Promise<{ ids: Int32Array; pairs: Pairs; seconds: number }> {
  const t0 = performance.now();
  const ids = Int32Array.from(ctx.rows.flatMap((_, i) => (ctx.facts[i].lines > 0 ? [i] : [])));
  const d = (ctx.vec[ids[0]] as Float32Array).length;
  const m = new Float32Array(ids.length * d);
  for (const [k, r] of ids.entries()) m.set(ctx.vec[r] as Float32Array, k * d);
  const pairs = await allPairs(m, ids.length, d, CONFIG.pairFloor);
  return { ids, pairs, seconds: Math.round((performance.now() - t0) / 100) / 10 };
}

export async function buildClusters(
  ctx: Ctx,
  scan: { ids: Int32Array; pairs: Pairs },
  withSignals: boolean,
): Promise<Built> {
  const es = buildEdges(ctx, scan.ids, scan.pairs, withSignals);
  const sym = symbolClusters(ctx, es);
  const symbolOf = new Map<number, string>();
  sym.raw.forEach((r, i) => {
    for (const row of r.rows) symbolOf.set(row, String(i));
  });
  const flows = await flowClusters(ctx, symbolOf);
  const lines = sourceReader();
  const clusters = rankClusters(ctx, [...sym.raw, ...flows]).map((c) => ({
    ...c,
    cardBytes: cardSize(renderCluster(ctx, c, lines)),
  }));
  return {
    ctx,
    clusters,
    stats: {
      symbolClusters: clusters.filter((c) => c.kind === 'symbol').length,
      flowClusters: clusters.filter((c) => c.kind === 'flow').length,
      edges: es.edges.size,
      dropped: es.dropped,
      sharedDropped: sym.sharedDropped,
      signals: es.signals,
      sizes: historyOf(clusters),
    },
  };
}

function loadedClusters(sha: string): { clusters: Cluster[] } & Record<string, unknown> {
  const f = readJson<{ indexSha: string; clusters: Cluster[] }>(CLUSTERS);
  if (f.indexSha !== sha)
    throw new Error('clusters.json is for another index; run bun run dup:sweep --clusters');
  return f;
}

function indexFresh(): boolean {
  const r = Bun.spawnSync(['bun', 'scripts/dedup/capindex.ts', '--check'], { cwd: ROOT });
  if (r.exitCode !== 0) console.error(r.stdout.toString() + r.stderr.toString());
  return r.exitCode === 0;
}

export function printRecall(label: string, r: RecallFigures): void {
  const proxy = r.confirmedHit / Math.max(1, r.confirmedHit + r.rejectedHit);
  console.log(
    `recall ${label}: confirmed ${r.confirmedHit}/${r.confirmed}, rejected hit ${r.rejectedHit}/${r.rejected}, proxy ${proxy.toFixed(2)}`,
  );
}

async function clustersCommand(dir: string): Promise<number> {
  if (!indexFresh()) return 1;
  const t0 = performance.now();
  const ctx = buildCtx(dir);
  const scan = await scanPairs(ctx);
  console.log(`pairs: ${scan.pairs.i.length} at ${CONFIG.pairFloor}+, ${scan.seconds} s`);
  const built = await buildClusters(ctx, scan, true);
  writeJson(CLUSTERS, {
    indexSha: ctx.sha,
    config: CONFIG,
    stats: { ...built.stats, pairSeconds: scan.seconds },
    clusters: built.clusters,
  });
  console.log(JSON.stringify(built.stats));
  console.log(
    `clusters: ${built.clusters.length} written, ${Math.round((performance.now() - t0) / 1000)} s`,
  );
  return 0;
}

async function recallCommand(dir: string): Promise<number> {
  if (!indexFresh()) return 1;
  const ctx = buildCtx(dir);
  const file = loadedClusters(ctx.sha);
  const entries = p807Entries(ctx);
  const full = recallOf(entries, file.clusters);
  const scan = await scanPairs(ctx);
  const mapOnly = recallOf(entries, (await buildClusters(ctx, scan, false)).clusters);
  writeJson(RECALL, {
    indexSha: ctx.sha,
    candidates: entries.map((e) => ({ ...e, hits: full.hits[e.id] })),
    figures: { full: { ...full, hits: undefined }, mapOnly: { ...mapOnly, hits: undefined } },
  });
  printRecall('chosen', full);
  printRecall('map only', mapOnly);
  const unresolved = entries.reduce((a, e) => a + e.unresolved.length, 0);
  console.log(`p807 members unresolved: ${unresolved}`);
  const proxy = full.confirmedHit / Math.max(1, full.confirmedHit + full.rejectedHit);
  const ok = full.confirmedHit / full.confirmed >= 0.9 && proxy >= 0.19;
  if (!ok) console.error('recall: below the bars (recall >= 0.90, proxy >= 0.19)');
  return ok ? 0 : 1;
}

async function main(): Promise<number> {
  const { values: o } = parseArgs({
    options: {
      clusters: { type: 'boolean', default: false },
      recall: { type: 'boolean', default: false },
      dir: { type: 'string' },
    },
  });
  const dir = resolve(o.dir ?? defaultDir());
  try {
    if (o.clusters) return await clustersCommand(dir);
    if (o.recall) return await recallCommand(dir);
  } catch (e) {
    console.error(`sweep: ${(e as Error).message}`);
    return 2;
  }
  console.error('usage: dup:sweep --clusters | --recall');
  return 2;
}

if (import.meta.main) main().then((c) => process.exit(c));
