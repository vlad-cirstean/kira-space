/**
 * Module scan for the feature pilot: one record per Go package dir and frontend module dir,
 * read from a working tree or from a git revision without checking it out. No AI, no index.
 */
import { Database } from 'bun:sqlite';
import { existsSync, readFileSync } from 'node:fs';
import { dirname, join, posix } from 'node:path';
import { byCodepoint, git, ROOT, readBlobs } from './config';
import { FAMILIES, type Family } from './families';
import { uiRules } from './primitives';

export type Lang = 'go' | 'ts';

export interface Source {
  label: string;
  files: string[];
  read(paths: readonly string[]): Map<string, string>;
}

export function treeSource(tree: string): Source {
  const files = git(['ls-files', '-z'], tree)
    .split('\0')
    .filter((f) => f && existsSync(join(tree, f)));
  return {
    label: tree,
    files,
    read: (paths) => new Map(paths.map((p) => [p, readFileSync(join(tree, p), 'utf8')])),
  };
}

export function revSource(rev: string, cwd: string = ROOT): Source {
  const files = git(['ls-tree', '-r', '-z', '--name-only', rev], cwd)
    .split('\0')
    .filter(Boolean)
    .sort(byCodepoint);
  return {
    label: rev,
    files,
    read: (paths) =>
      new Map([...readBlobs(rev, paths, cwd)].map(([p, b]) => [p, b ? b.toString('utf8') : ''])),
  };
}

export interface Module {
  dir: string;
  lang: Lang;
  files: string[];
  lines: number;
  doc: string;
  exports: string[];
  /** Capability and third-party imports. */
  caps: string[];
  /** In-repo modules imported, with importing file counts. */
  imports: Map<string, number>;
  /** Family ids whose seam this module is (`notIn` path or `lib` path), and ids it adopts. */
  owns: string[];
  adopts: string[];
  /** `U` rules whose owner file sits in this module. */
  uOwner: string[];
}

export interface Scan {
  label: string;
  modules: Map<string, Module>;
  fileModule: Map<string, string>;
}

const GO_MOD = 'github.com/kirathecat/kira-studio';
const GO_SKIP =
  /(^|\/)(testdata|vendor|node_modules|flowharness|flowtest|testsupport|ipcfixture|layeringtest|testx|tests|adapters)(\/|$)|test\/|[a-z]test$/;
const TS_ROOT = /^(?:apps\/[^/]+\/frontend\/(?:src|mobile)|packages\/(?:[^/]+\/src|shared))\//;
const TS_SKIP = /\.(?:spec|test)\.|\.d\.ts$|(^|\/)(?:__tests__|tests|testdata|fixtures|stories)\//;
/** Standard-library packages that name a capability; every third-party import counts as one too. */
const GO_CAP_STD =
  /^(?:os\/(?:exec|signal|user)|syscall|net|net\/http(?:\/\w+)?|crypto\/[\w/]+|container\/\w+|archive\/\w+|compress\/\w+|database\/sql|text\/template|html\/template|plugin)$/;
/** Frontend libraries every module uses; a fan-in on them names no feature. */
const TS_NOISE = new Set([
  'vue',
  'pinia',
  '@vueuse/core',
  '@tanstack/vue-query',
  'vue-i18n',
  'lucide-vue-next',
  'reka-ui',
  'radix-vue',
  'class-variance-authority',
  'clsx',
  'tailwind-merge',
  'vue-router',
]);

export const isTsFile = (f: string): boolean => /\.(?:ts|tsx|vue)$/.test(f);

function goPackages(src: Source): Map<string, string[]> {
  const by = new Map<string, string[]>();
  for (const f of src.files) {
    if (!f.endsWith('.go') || f.endsWith('_test.go') || GO_SKIP.test(dirname(f))) continue;
    by.set(dirname(f), [...(by.get(dirname(f)) ?? []), f]);
  }
  return by;
}

function tsModules(src: Source): Map<string, string[]> {
  const by = new Map<string, string[]>();
  for (const f of src.files) {
    if (!isTsFile(f) || !TS_ROOT.test(f) || TS_SKIP.test(f)) continue;
    by.set(dirname(f), [...(by.get(dirname(f)) ?? []), f]);
  }
  return by;
}

const oneLine = (t: string): string => t.replace(/\s+/g, ' ').trim();

function firstSentence(text: string, max: number): string {
  const t = oneLine(text);
  const first = /^(.*?[.!?])(?:\s|$)/.exec(t)?.[1] ?? t;
  return first.length > max ? `${first.slice(0, max - 1)}\u2026` : first;
}

function goDoc(texts: readonly string[]): string {
  for (const text of texts) {
    const m = /((?:^\/\/[^\n]*\n)+)package\s+\w+/m.exec(text);
    const body = m?.[1]
      .split('\n')
      .map((l) => l.replace(/^\/\/ ?/, ''))
      .join(' ');
    if (body && /^\s*Package /.test(body)) return firstSentence(body, 180);
  }
  return '';
}

function tsDoc(texts: readonly string[]): string {
  for (const text of texts) {
    const head = text.replace(/^\s*<script[^>]*>\s*/, '');
    const block = /^\s*\/\*\*?([\s\S]*?)\*\//.exec(head)?.[1];
    const lines = /^(?:\s*\/\/[^\n]*\n)+/.exec(head)?.[0];
    const raw = block ?? lines;
    if (!raw) continue;
    const t = raw
      .split('\n')
      .map((l) => l.replace(/^\s*(?:\*|\/\/)\s?/, ''))
      .join(' ');
    if (oneLine(t)) return firstSentence(t, 160);
  }
  return '';
}

function goExports(texts: readonly string[]): string[] {
  const types = new Set<string>();
  const funcs = new Set<string>();
  for (const text of texts) {
    for (const m of text.matchAll(/^type\s+([A-Z]\w*)/gm)) types.add(m[1]);
    for (const m of text.matchAll(/^func\s+([A-Z]\w*)/gm)) funcs.add(m[1]);
  }
  return [...types, ...funcs];
}

function tsExports(files: readonly string[], texts: readonly string[]): string[] {
  const out = new Set<string>();
  files.forEach((f, i) => {
    if (f.endsWith('.vue')) out.add(posix.basename(f, '.vue'));
    for (const m of texts[i].matchAll(
      /^export\s+(?:default\s+)?(?:async\s+)?(?:function\*?|const|class|interface|type|enum)\s+(\w+)/gm,
    ))
      out.add(m[1]);
  });
  return [...out];
}

function goImports(text: string): string[] {
  const out: string[] = [];
  for (const b of text.matchAll(/^import\s*\(([\s\S]*?)^\)/gm))
    for (const m of b[1].matchAll(/"([^"]+)"/g)) out.push(m[1]);
  for (const m of text.matchAll(/^import\s+(?:[\w.]+\s+)?"([^"]+)"/gm)) out.push(m[1]);
  return out;
}

function tsSpecifiers(text: string): string[] {
  const out: string[] = [];
  for (const m of text.matchAll(
    /(?:^|[\s;])(?:import|export)\s[^'"]*?from\s*['"]([^'"]+)['"]|(?:^|[\s;])import\s*['"]([^'"]+)['"]|import\(\s*['"]([^'"]+)['"]\s*\)/gm,
  ))
    out.push(m[1] ?? m[2] ?? m[3]);
  return out;
}

/** Package name of a bare specifier: `@scope/name` or `name`. */
const bareName = (spec: string): string =>
  spec.startsWith('@') ? spec.split('/').slice(0, 2).join('/') : spec.split('/')[0];

const TS_ALIAS: [string, string][] = [
  ['@ade/', 'src/ade/v2/'],
  ['@/', 'src/'],
  ['@shared/', '../../../packages/shared/'],
  ['@theme/', '../../../packages/theme/src/'],
  ['@workbench/', '../../../packages/workbench/src/'],
];

function tsTarget(file: string, spec: string, known: ReadonlySet<string>): string | null {
  let base: string | null = null;
  const app = /^(apps\/[^/]+\/frontend)\//.exec(file)?.[1];
  if (spec.startsWith('.')) base = posix.join(dirname(file), spec);
  else if (spec.startsWith('@kira/')) {
    const [, pkg, ...rest] = spec.split('/');
    base = posix.join('packages', pkg, pkg === 'shared' ? '' : 'src', ...rest);
  } else {
    const hit = TS_ALIAS.find(([a]) => spec.startsWith(a));
    if (hit && app) base = posix.join(app, hit[1], spec.slice(hit[0].length));
  }
  if (base === null) return null;
  const cut = base.replace(/\.(?:ts|tsx|vue|js)$/, '');
  if (known.has(cut)) return cut;
  return known.has(dirname(cut)) ? dirname(cut) : null;
}

const libText = (f: Family, lang: Lang): RegExp | undefined => f.lib?.[lang];

const isCapSpec = (name: string): boolean =>
  !TS_NOISE.has(name) && !/^(?:@kira\/|@bindings|\/wails|node:)/.test(name);

type Fill = (m: Module, texts: string[], known: ReadonlySet<string>) => void;

const fillGo: Fill = (m, texts, known) => {
  m.exports = goExports(texts);
  const caps = new Set<string>();
  for (const t of texts)
    for (const imp of new Set(goImports(t))) {
      if (imp.startsWith(`${GO_MOD}/`)) {
        const target = imp.slice(GO_MOD.length + 1);
        if (target !== m.dir && known.has(target))
          m.imports.set(target, (m.imports.get(target) ?? 0) + 1);
      } else if (GO_CAP_STD.test(imp) || /^[^/]*\./.test(imp)) caps.add(imp);
    }
  m.caps = [...caps].sort(byCodepoint);
};

const fillTs: Fill = (m, texts, known) => {
  m.exports = tsExports(m.files, texts);
  const caps = new Set<string>();
  m.files.forEach((f, i) => {
    for (const spec of new Set(tsSpecifiers(texts[i]))) {
      const target = tsTarget(f, spec, known);
      if (target) {
        if (target !== m.dir) m.imports.set(target, (m.imports.get(target) ?? 0) + 1);
      } else if (!spec.startsWith('.') && !TS_ALIAS.some(([a]) => spec.startsWith(a))) {
        if (isCapSpec(bareName(spec))) caps.add(bareName(spec));
      }
    }
  });
  m.caps = [...caps].sort(byCodepoint);
};

/** Families whose seam this module is or adopts, and the `U` rules it owns files of. */
function fillGuards(m: Module, joined: string, ui: ReturnType<typeof uiRules>): void {
  for (const f of FAMILIES) {
    if (ownsFamily(m.dir, m.lang, f)) m.owns.push(f.id);
    else if (libText(f, m.lang)?.test(joined)) m.adopts.push(f.id);
  }
  const names = new Set(m.files.map((f) => posix.basename(f)));
  m.uOwner = ui.filter((r) => r.owners.split('|').some((o) => names.has(o))).map((r) => r.id);
}

/** Path half of the family guard: `dir` is the family's `notIn` owner or its `lib` path. */
export function ownsFamily(dir: string, lang: Lang, family: Family): boolean {
  const place = `${dir}/`;
  return (
    (family[lang]?.notIn?.test(place) ?? false) || (libText(family, lang)?.test(place) ?? false)
  );
}

export interface LiveModule {
  dir: string;
  lang: Lang;
  files: string[];
  doc: string;
}

const tsFirst = (files: readonly string[]) => {
  const index = (f: string) => Number(posix.basename(f).startsWith('index.'));
  return [...files.keys()].sort((a, b) => index(files[b]) - index(files[a]) || a - b);
};

function listWithText(src: Source): { live: LiveModule[]; text: Map<string, string> } {
  const go = goPackages(src);
  const ts = tsModules(src);
  const text = src.read([...go.values(), ...ts.values()].flat());
  const gen = new Set(
    [...text]
      .filter(([, t]) => /^\/\/ Code generated .* DO NOT EDIT/m.test(t.slice(0, 400)))
      .map(([f]) => f),
  );
  const by = new Map<string, LiveModule>();
  const add = (dir: string, lang: Lang, files: string[]) => {
    const kept = files.filter((f) => !gen.has(f));
    if (kept.length === 0) return;
    const texts = kept.map((f) => text.get(f) ?? '');
    const doc = lang === 'go' ? goDoc(texts) : tsDoc(tsFirst(kept).map((i) => texts[i]));
    // A dir holding both languages keeps the frontend module.
    by.set(dir, { dir, lang, files: kept, doc });
  };
  for (const [dir, files] of go) add(dir, 'go', files);
  for (const [dir, files] of ts) add(dir, 'ts', files);
  return { live: [...by.values()], text };
}

/** Live modules without imports, exports or caps: cheap enough for a lint step. */
export function listModules(src: Source): LiveModule[] {
  return listWithText(src).live;
}

export function scanSource(src: Source): Scan {
  const { live, text } = listWithText(src);
  const ui = uiRules(readSafe(src, 'scripts/check-ui-primitives.sh'));
  const modules = new Map<string, Module>();
  const fileModule = new Map<string, string>();
  for (const l of live)
    modules.set(l.dir, {
      dir: l.dir,
      lang: l.lang,
      files: l.files,
      lines: 0,
      doc: l.doc,
      exports: [],
      caps: [],
      imports: new Map(),
      owns: [],
      adopts: [],
      uOwner: [],
    });
  const known = new Set(modules.keys());
  for (const m of modules.values()) {
    const texts = m.files.map((f) => text.get(f) ?? '');
    for (const f of m.files) fileModule.set(f, m.dir);
    m.lines = texts.reduce((a, t) => a + (t === '' ? 0 : t.split('\n').length), 0);
    (m.lang === 'go' ? fillGo : fillTs)(m, texts, known);
    fillGuards(m, texts.join('\n'), ui);
  }
  return { label: src.label, modules, fileModule };
}

function readSafe(src: Source, path: string): string {
  return src.files.includes(path) ? (src.read([path]).get(path) ?? '') : '';
}

export interface Call {
  from: string;
  to: string;
  callee: string;
  kind: string;
}

/** Cross-module edges of the CodeGraph db of `tree` (null without a db). */
export function loadCalls(scan: Scan, tree: string): Call[] | null {
  const path = join(tree, '.codegraph', 'codegraph.db');
  if (!existsSync(path)) return null;
  const db = new Database(path, { readonly: true });
  const rows = db
    .query(
      `select s.file_path sf, t.file_path tf, t.name tn, e.kind ek
       from edges e join nodes s on s.id = e.source join nodes t on t.id = e.target
       where e.kind in ('calls', 'instantiates', 'references') and s.file_path != t.file_path`,
    )
    .all() as { sf: string; tf: string; tn: string; ek: string }[];
  db.close();
  const out: Call[] = [];
  for (const r of rows) {
    const from = scan.fileModule.get(r.sf);
    const to = scan.fileModule.get(r.tf);
    if (from && to && from !== to) out.push({ from, to, callee: `${to}#${r.tn}`, kind: r.ek });
  }
  return out;
}

/** Module to module use counts: edges when a db is present, else import counts. */
export function usesOf(
  scan: Scan,
  calls: readonly Call[] | null,
): Map<string, Map<string, number>> {
  const out = new Map<string, Map<string, number>>();
  const add = (a: string, b: string, n: number) => {
    const m = out.get(a) ?? new Map<string, number>();
    m.set(b, (m.get(b) ?? 0) + n);
    out.set(a, m);
  };
  if (calls) for (const c of calls) add(c.from, c.to, 1);
  else for (const m of scan.modules.values()) for (const [t, n] of m.imports) add(m.dir, t, n);
  return out;
}

/** A module owns the family's seam, adopts it, or imports a module that does. */
function reachesSeam(scan: Scan, dir: string, family: string): boolean {
  const has = (d: string) => {
    const m = scan.modules.get(d);
    return m ? m.owns.includes(family) || m.adopts.includes(family) : false;
  };
  const m = scan.modules.get(dir);
  return has(dir) || [...(m?.imports.keys() ?? [])].some(has);
}

/** Guard decision for a member set: some seamed family owns or is adopted by every member. */
export function guardOf(
  scan: Scan,
  members: readonly string[],
  hints: { caps: readonly string[]; words: readonly string[] },
): { guarded: boolean; family?: string; unowned?: string[] } {
  const assoc = new Set(hints.caps.flatMap((c) => CAP_FAMILY[c] ?? []));
  for (const f of FAMILIES) {
    const seamed = f.lib?.go || f.lib?.ts || f.go?.notIn || f.ts?.notIn;
    if (!seamed) continue;
    if (!assoc.has(f.id) && !wordsHit(f.id, hints.words)) continue;
    const bad = members.filter((m) => !reachesSeam(scan, m, f.id));
    if (bad.length === 0) return { guarded: true, family: f.id };
  }
  return { guarded: false };
}

/** Capability imports that a family guards. */
export const CAP_FAMILY: Record<string, string[]> = {
  'github.com/fsnotify/fsnotify': ['file-watch'],
  'golang.org/x/sync/singleflight': ['singleflight'],
  'github.com/cenkalti/backoff/v4': ['retry'],
  'github.com/cenkalti/backoff/v5': ['retry'],
  'crypto/rand': ['id-gen'],
};

/** Id words against feature words, prefix-tolerant (`file`/`files`, `watch`/`watching`). */
function wordsHit(id: string, words: readonly string[]): boolean {
  const idWords = id.split('-');
  const have = words.map((w) => w.toLowerCase());
  return idWords.every((w) =>
    have.some((h) => (h.startsWith(w) || (w.startsWith(h) && h.length >= 4)) && h.length >= 3),
  );
}

const SHORT = /^apps\/kira-space\//;

const listNames = (names: readonly string[], n: number): string =>
  [...names.slice(0, n), ...(names.length > n ? [`(+${names.length - n})`] : [])].join(', ');

export function renderCard(
  m: Module,
  uses: ReadonlyMap<string, number> | undefined,
  showUses: boolean,
): string {
  const top = [...(uses ?? [])]
    .sort((a, b) => b[1] - a[1] || byCodepoint(a[0], b[0]))
    .slice(0, 6)
    .map(([d, n]) => `${d.replace(SHORT, '')}(${n})`);
  const owns = [
    ...m.owns.map((f) => `seam ${f}`),
    ...m.adopts.map((f) => `uses ${f}`),
    ...m.uOwner,
  ];
  const lines = [
    `## ${m.dir} ${m.lang} ${m.lines}L`,
    `doc: ${m.doc || '-'}`,
    `exports: ${listNames(m.exports, 14) || '-'}`,
    `caps: ${m.caps.length > 0 ? listNames(m.caps, 10) : '-'}`,
  ];
  if (showUses) lines.push(`calls: ${top.join(' ') || '-'}`);
  if (owns.length > 0) lines.push(`guard: ${owns.join(', ')}`);
  return lines.join('\n');
}

export function renderCards(scan: Scan, lang: Lang, calls: readonly Call[] | null): string {
  const uses = usesOf(scan, calls);
  return [...scan.modules.values()]
    .filter((m) => m.lang === lang)
    .sort((a, b) => byCodepoint(a.dir, b.dir))
    .map((m) => renderCard(m, uses.get(m.dir), true))
    .join('\n\n');
}
