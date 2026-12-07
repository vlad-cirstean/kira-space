/**
 * Map arm of the feature pilot: candidate feature families from four deterministic signals
 * over the module scan, the CodeGraph edges and the capability index. No AI.
 *   S1 capability import fan-in, S2 shared seam primitives, S3 label stems per module,
 *   S4 module-level vector neighbours.
 */
import { createHash } from 'node:crypto';
import type { Row } from './capindex';
import { byCodepoint } from './config';
import { CAP_FAMILY, type Call, guardOf, type Lang, type Scan, usesOf } from './featscan';
import { components } from './sweep';
import { splitWords } from './words';

export const MAX_MEMBERS = 12;
const MIN_MEMBERS = 3;
const MIN_STEM_LINES = 40;
/** A primitive used by fewer modules than this is no seam; more is a vocabulary word. */
const PRIM_MIN = 3;
const PRIM_MAX = 25;
/** A package called from more modules than this is vocabulary (ids, ipcerr), not a seam. */
const SOURCE_MAX = 20;
/** A pair needs one primitive this rare: two ubiquitous seams (ids, ipcerr) name no feature. */
const PRIM_RARE = 12;
/** Member lines past this stop counting toward the rank: one giant module is not a feature. */
const RANK_CAP = 2000;
/** Agreeing signals multiply the rank, up to this many. */
const SIGNAL_CAP = 6;

export interface Cand {
  id: string;
  lang: Lang;
  packages: string[];
  signals: string[];
  caps: string[];
  words: string[];
  lines: number;
  rank: number;
}

export interface Raw {
  signal: string;
  lang: Lang;
  packages: string[];
  caps?: string[];
  words?: string[];
}

export const sha8 = (parts: readonly string[]): string =>
  createHash('sha1').update(parts.join('\n')).digest('hex').slice(0, 8);

export const jaccard = (a: readonly string[], b: readonly string[]): number => {
  const sb = new Set(b);
  const inter = a.filter((x) => sb.has(x)).length;
  return inter / (a.length + b.length - inter);
};

const langOf = (scan: Scan, dir: string): Lang => scan.modules.get(dir)?.lang ?? 'go';

/** S1: modules importing the same capability, the capability's own seam excluded. */
export function s1(scan: Scan): {
  raws: Raw[];
  broad: string[];
  seamOnly: Record<string, string[]>;
} {
  const by = new Map<string, string[]>();
  for (const m of scan.modules.values())
    for (const c of m.caps)
      by.set(`${m.lang}\0${c}`, [...(by.get(`${m.lang}\0${c}`) ?? []), m.dir]);
  const raws: Raw[] = [];
  const broad: string[] = [];
  const seamOnly: Record<string, string[]> = {};
  for (const [key, importers] of by) {
    const [lang, cap] = key.split('\0') as [Lang, string];
    const fams = CAP_FAMILY[cap] ?? [];
    const rest = importers.filter((d) => !scan.modules.get(d)?.owns.some((f) => fams.includes(f)));
    if (rest.length < importers.length && rest.length < MIN_MEMBERS) seamOnly[cap] = importers;
    if (rest.length < MIN_MEMBERS) continue;
    if (rest.length > MAX_MEMBERS) {
      broad.push(`${cap} ${rest.length}`);
      continue;
    }
    raws.push({
      signal: `s1 import ${cap}`,
      lang,
      packages: rest,
      caps: [cap],
      words: splitWords(cap.split('/').pop() ?? cap),
    });
  }
  return { raws, broad, seamOnly };
}

/** Primitives per module: capability imports and, with edges, called symbols of other modules. */
function primitivesOf(scan: Scan, calls: readonly Call[] | null) {
  const per = new Map<string, Set<string>>();
  const add = (dir: string, p: string) => per.set(dir, (per.get(dir) ?? new Set()).add(p));
  for (const m of scan.modules.values()) {
    for (const c of m.caps) add(m.dir, `cap:${c}`);
    if (!calls) for (const t of m.imports.keys()) add(m.dir, `pkg:${t}`);
  }
  for (const c of calls ?? []) if (c.kind !== 'references') add(c.from, `sym:${c.callee}`);
  return per;
}

const sourceOfPrim = (p: string): string => (p.startsWith('sym:') ? p.slice(4, p.indexOf('#')) : p);

/** Primitives worth pairing, with their module counts: a seam, not a vocabulary word. */
function seamPrimitives(per: ReadonlyMap<string, ReadonlySet<string>>) {
  const users = new Map<string, number>();
  const sourceUsers = new Map<string, Set<string>>();
  for (const [dir, set] of per)
    for (const p of set) {
      users.set(p, (users.get(p) ?? 0) + 1);
      sourceUsers.set(sourceOfPrim(p), (sourceUsers.get(sourceOfPrim(p)) ?? new Set()).add(dir));
    }
  const ok = (p: string) =>
    (users.get(p) ?? 0) >= PRIM_MIN &&
    (users.get(p) ?? 0) <= PRIM_MAX &&
    (sourceUsers.get(sourceOfPrim(p))?.size ?? 0) <= SOURCE_MAX;
  return { users, ok };
}

const primWords = (p: string): string[] =>
  splitWords(
    p
      .replace(/^(cap|sym|pkg):/, '')
      .split(/[#/]/)
      .pop() ?? '',
  );

/** S2: modules sharing at least two primitives of different sources. */
export function s2(scan: Scan, calls: readonly Call[] | null): Raw[] {
  const per = primitivesOf(scan, calls);
  const { users, ok } = seamPrimitives(per);
  const pairs = new Map<string, Set<string>>();
  for (const [dir, set] of per) {
    const list = [...set].filter(ok).sort(byCodepoint);
    for (let i = 0; i < list.length; i++)
      for (let j = i + 1; j < list.length; j++) {
        if (sourceOfPrim(list[i]) === sourceOfPrim(list[j])) continue;
        if (Math.min(users.get(list[i]) ?? 0, users.get(list[j]) ?? 0) > PRIM_RARE) continue;
        const k = `${list[i]}\0${list[j]}`;
        pairs.set(k, (pairs.get(k) ?? new Set()).add(dir));
      }
  }
  const raws: Raw[] = [];
  for (const [k, dirs] of pairs) {
    if (dirs.size < MIN_MEMBERS || dirs.size > MAX_MEMBERS) continue;
    const prims = k.split('\0');
    const lang = langOf(scan, [...dirs][0]);
    // Frontend components are composed, never "called": only functions and composables are seams.
    if (lang === 'ts' && prims.some((p) => /#[A-Z]/.test(p))) continue;
    if ([...dirs].some((d) => langOf(scan, d) !== lang)) continue;
    raws.push({
      signal: `s2 co-use ${prims.map((p) => p.replace(/^(cap|sym|pkg):/, '')).join(' + ')}`,
      lang,
      packages: [...dirs],
      caps: prims.filter((p) => p.startsWith('cap:')).map((p) => p.slice(4)),
      words: prims.flatMap(primWords),
    });
  }
  return raws;
}

/** S3: `verb.object` label stems that at least three modules implement with 40 or more lines. */
export function s3(
  scan: Scan,
  rows: readonly Row[],
  span: (file: string, line: number) => number,
): { raws: Raw[]; broad: string[] } {
  const by = new Map<string, Map<string, number>>();
  for (const r of rows) {
    const dir = scan.fileModule.get(r.file);
    if (!dir || r.label === '-') continue;
    const stem = r.label.split('.').slice(0, 2).join('.');
    const m = by.get(stem) ?? new Map<string, number>();
    m.set(dir, (m.get(dir) ?? 0) + span(r.file, r.line));
    by.set(stem, m);
  }
  const raws: Raw[] = [];
  const broad: string[] = [];
  for (const [stem, mods] of by) {
    for (const lang of ['go', 'ts'] as const) {
      const dirs = [...mods]
        .filter(([d, n]) => n >= MIN_STEM_LINES && langOf(scan, d) === lang)
        .map(([d]) => d);
      if (dirs.length < MIN_MEMBERS) continue;
      if (dirs.length > MAX_MEMBERS) broad.push(`${stem} ${lang} ${dirs.length}`);
      else raws.push({ signal: `s3 stem ${stem}`, lang, packages: dirs, words: splitWords(stem) });
    }
  }
  return { raws, broad };
}

const norm = (v: Float32Array): Float32Array => {
  let s = 0;
  for (const x of v) s += x * x;
  const n = Math.sqrt(s) || 1;
  return v.map((x) => x / n);
};

/** S4: modules whose mean row vector is close, as connected components of 3 to 12 modules. */
export function s4(
  scan: Scan,
  rows: readonly Row[],
  vec: (r: Row) => Float32Array | undefined,
  cut: number,
): Raw[] {
  const sums = new Map<string, { v: Float32Array; n: number }>();
  for (const r of rows) {
    const dir = scan.fileModule.get(r.file);
    const v = vec(r);
    if (!dir || !v || r.label === '-') continue;
    const cur = sums.get(dir) ?? { v: new Float32Array(v.length), n: 0 };
    const u = norm(v);
    for (let i = 0; i < u.length; i++) cur.v[i] += u[i];
    cur.n += 1;
    sums.set(dir, cur);
  }
  const raws: Raw[] = [];
  for (const lang of ['go', 'ts'] as const) {
    const dirs = [...sums]
      .filter(([d, s]) => s.n >= 3 && langOf(scan, d) === lang)
      .map(([d]) => d)
      .sort(byCodepoint);
    const mean = dirs.map((d) => norm((sums.get(d) as { v: Float32Array }).v));
    const edges: { a: number; b: number; cos: number; hold: boolean }[] = [];
    for (let i = 0; i < dirs.length; i++)
      for (let j = i + 1; j < dirs.length; j++) {
        let c = 0;
        for (let k = 0; k < mean[i].length; k++) c += mean[i][k] * mean[j][k];
        if (c >= cut) edges.push({ a: i, b: j, cos: c, hold: false });
      }
    const ids = dirs.map((_, i) => i);
    const split = (members: number[], es: typeof edges, level: number): void => {
      for (const comp of components(
        members,
        es.filter((e) => e.cos >= level),
      )) {
        if (comp.length < MIN_MEMBERS) continue;
        if (comp.length > MAX_MEMBERS && level < 0.995) split(comp, es, level + 0.005);
        else if (comp.length <= MAX_MEMBERS)
          raws.push({
            signal: `s4 vector neighbours cos>=${level.toFixed(3)}`,
            lang,
            packages: comp.map((i) => dirs[i]),
          });
      }
    };
    split(ids, edges, cut);
  }
  return raws;
}

export interface Pool {
  candidates: Cand[];
  guarded: { id: string; packages: string[]; family: string; signals: string[] }[];
  consumers: { id: string; packages: string[]; seam: string }[];
}

/** Ranks, merges (Jaccard >= 0.5), and drops guarded families and consumers of one member seam. */
export function finalize(scan: Scan, raws: readonly Raw[], calls: readonly Call[] | null): Pool {
  const uses = usesOf(scan, calls);
  const sized = raws
    .map((r) => {
      const packages = [...new Set(r.packages)].sort(byCodepoint);
      const lines = packages.reduce((a, d) => a + (scan.modules.get(d)?.lines ?? 0), 0);
      const capped = packages.reduce(
        (a, d) => a + Math.min(RANK_CAP, scan.modules.get(d)?.lines ?? 0),
        0,
      );
      return { r, packages, lines, rank: capped * packages.length };
    })
    .filter((x) => x.packages.length >= MIN_MEMBERS && x.packages.length <= MAX_MEMBERS)
    .sort((a, b) => b.rank - a.rank || byCodepoint(a.packages.join(), b.packages.join()));
  const merged: Cand[] = [];
  for (const x of sized) {
    const hit = merged.find((c) => c.lang === x.r.lang && jaccard(c.packages, x.packages) >= 0.5);
    if (hit) {
      hit.signals.push(x.r.signal);
      hit.caps = [...new Set([...hit.caps, ...(x.r.caps ?? [])])];
      hit.words = [...new Set([...hit.words, ...(x.r.words ?? [])])];
      continue;
    }
    merged.push({
      id: `M-${sha8([x.r.lang, ...x.packages])}`,
      lang: x.r.lang,
      packages: x.packages,
      signals: [x.r.signal],
      caps: x.r.caps ?? [],
      words: x.r.words ?? [],
      lines: x.lines,
      rank: x.rank,
    });
  }
  for (const c of merged) c.rank *= Math.min(c.signals.length, SIGNAL_CAP);
  merged.sort((a, b) => b.rank - a.rank || byCodepoint(a.id, b.id));
  const pool: Pool = { candidates: [], guarded: [], consumers: [] };
  for (const c of merged) {
    const g = guardOf(scan, c.packages, { caps: c.caps, words: c.words });
    if (g.guarded) {
      pool.guarded.push({
        id: c.id,
        packages: c.packages,
        family: g.family ?? '',
        signals: c.signals,
      });
      continue;
    }
    const seam = c.packages.find((m) =>
      c.packages.every((o) => o === m || (uses.get(o)?.get(m) ?? 0) > 0),
    );
    if (seam) pool.consumers.push({ id: c.id, packages: c.packages, seam });
    else pool.candidates.push(c);
  }
  return pool;
}
