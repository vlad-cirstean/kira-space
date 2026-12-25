#!/usr/bin/env bun
/**
 * GPUI style guard, lower-only per crate. Usage: bun run lint:gpui-style [--update]
 * Counts hand-typed values in non-test code of screens, `core`, `widget` and `kira-ui`: `px(<n>)`
 * and `rems(<n>)` with zero skipped (`px`), `f32` and `Pixels` constants that reach a length
 * (`const`), numeric style steps (`step`) and typed `font_family("..")` names (`font`). In screens
 * it also counts `px(lengths::..)` (`token`), where the scales of `kira-ui` belong, and holds each
 * screen's own-look sites in parts per thousand of its shared and own-look sites (`own`).
 * `kira-ui/src/scale.rs` is the only place that may name values: there is no comment escape.
 * The component share (gpuiShare.ts) is reported beside them.
 */
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { git, ROOT, readJson } from '../dedup/config';
import {
  crateShare,
  isScreen,
  type OwnSite,
  ownRate,
  screenShares,
  sharedExports,
  summary,
  total,
  UI_CRATE,
} from './gpuiShare';
import { type Crate, closing, lineAt, loadCrates, type SourceFile } from './gpuiSource';
import { type Baseline, type Metrics, runRatchet } from './ratchet';

const SCOPE = new Set(['slice', 'app', 'core', 'widget']);
const SCALE = '/kira-ui/src/scale.rs';
const TOKENS = 'packages/theme/src/tokens.css';

export type Kind = 'px' | 'const' | 'step' | 'font' | 'token';
export interface Site {
  kind: Kind;
  crate: string;
  file: string;
  line: number;
  text: string;
  hint: string;
}

const PX = /(?<![\w.])(?:px|rems)\(\s*-?\s*(\d[\d_]*(?:\.\d*)?)(?:_?f32)?\s*\)/g;
const STEP =
  /(?:\.|::)(?:(?:p|m)[trblxy]?|gap(?:_[xy])?|[wh]|size|(?:min|max)_(?:w|h|size)|top|left|right|bottom|inset)_(?:neg_)?([1-9]\d*(?:p\d)?|0p\d)\b/g;
const TOKEN = /(?<![\w.])px\(\s*(?:\w+::)*lengths::(\w+)/g;
const FONT = /\.font_family\(\s*(?:SharedString::from\(\s*)?"/g;
const CONST = /\bconst\s+([A-Z_][A-Z0-9_]*)\s*:\s*(f32|Pixels)\s*=\s*([^;]*);/g;
/** Calls whose arguments are lengths. */
const LENGTH_CALL =
  /(?:(?<![\w.])(?:px|rems)|\.(?:(?:p|m)[trblxy]?|gap(?:_[xy])?|[wh]|size|(?:min|max)_(?:w|h|size)|top|left|right|bottom|inset|rounded\w*))\s*\(/g;
const NONZERO = /(?<![\w.])(?=[\d_.]*[1-9])\d[\d_]*(?:\.\d*)?/;
const NAME = /\b[A-Z_][A-Z0-9_]*\b/g;

/** Length tokens by value, as `lengths::` names; the short scale names first. */
export function lengthTokens(css: string): Map<number, string[]> {
  const out = new Map<number, string[]>();
  for (const m of css.matchAll(/--kira-([a-z0-9-]+):\s*(\d+(?:\.\d+)?)px\s*;/g)) {
    const name = `lengths::${m[1].replaceAll('-', '_').toUpperCase()}`;
    out.set(Number(m[2]), [...(out.get(Number(m[2])) ?? []), name]);
  }
  for (const names of out.values())
    names.sort((a, b) => Number(!/::S_/.test(a)) - Number(!/::S_/.test(b)));
  return out;
}

interface Constant {
  name: string;
  file: SourceFile;
  crate: string;
  public: boolean;
  index: number;
  pixels: boolean;
  init: string;
  reaches: boolean;
}

/** Constants of `crates` that hold a typed number and end up as a length. */
function lengthConstants(crates: readonly Crate[]): Constant[] {
  const all: Constant[] = crates.flatMap((c) =>
    c.files.flatMap((file) =>
      [...file.code.matchAll(CONST)].map((m) => ({
        name: m[1],
        file,
        crate: c.name,
        public: /\bpub\s+$/.test(file.code.slice(Math.max(0, m.index - 8), m.index)),
        index: m.index,
        pixels: m[2] === 'Pixels',
        init: m[3],
        reaches: false,
      })),
    ),
  );
  /** The constants a use of `name` in `file` may mean: its own file's, else the crate's. */
  const targets = (name: string, file: SourceFile, crate: string): Constant[] => {
    const here = all.filter((k) => k.name === name && k.file === file);
    return here.length > 0
      ? here
      : all.filter((k) => k.name === name && (k.crate === crate || k.public));
  };
  const queue: Constant[] = [];
  const reach = (k: Constant) => {
    if (k.reaches) return;
    k.reaches = true;
    queue.push(k);
  };
  for (const c of crates) {
    for (const file of c.files) {
      for (const m of file.code.matchAll(LENGTH_CALL)) {
        const open = m.index + m[0].length - 1;
        const args = file.code.slice(open, closing(file.code, open));
        for (const [name] of args.matchAll(NAME))
          for (const k of targets(name, file, c.name)) reach(k);
      }
    }
  }
  for (const k of all) if (k.pixels) reach(k);
  for (let k = queue.pop(); k; k = queue.pop())
    for (const [name] of k.init.matchAll(NAME))
      for (const next of targets(name, k.file, k.crate)) reach(next);
  // An alias of a token types no value; one built on a typed constant does.
  const typed = (k: Constant, seen: Set<Constant>): boolean => {
    if (NONZERO.test(k.init)) return true;
    seen.add(k);
    return [...k.init.matchAll(NAME)].some(([name]) =>
      targets(name, k.file, k.crate).some((n) => !seen.has(n) && typed(n, seen)),
    );
  };
  return all.filter((k) => k.reaches && typed(k, new Set()));
}

export function styleSites(
  crates: readonly Crate[],
  tokens: ReadonlyMap<number, string[]> = new Map(),
): Site[] {
  const scoped = crates
    .filter((c) => SCOPE.has(c.layer) || c.name === UI_CRATE)
    .map((c) => ({ ...c, files: c.files.filter((f) => !f.path.endsWith(SCALE)) }));
  const sites: Site[] = [];
  const add = (kind: Kind, crate: string, file: SourceFile, index: number, hint: string) => {
    const line = lineAt(file.code, index);
    const text = file.lines[line - 1].trim();
    sites.push({ kind, crate, file: file.path, line, text, hint });
  };
  const token = (value: number) =>
    tokens.get(value)?.slice(0, 3).join(' or ') ??
    `a named value in kira-ui/src/scale.rs (${value} px)`;
  for (const c of scoped) {
    for (const file of c.files) {
      for (const m of file.code.matchAll(PX)) {
        const value = Number(m[1].replaceAll('_', ''));
        if (value !== 0) add('px', c.name, file, m.index, token(value));
      }
      for (const m of file.code.matchAll(STEP))
        add('step', c.name, file, m.index, token(Number(m[1].replace('p', '.')) * 4));
      for (const m of file.code.matchAll(FONT))
        add('font', c.name, file, m.index, 'DATA_FONT, or a named font in kira-ui');
      if (!isScreen(c)) continue;
      for (const m of file.code.matchAll(TOKEN))
        add('token', c.name, file, m.index, 'a scale of kira-ui/src/scale.rs, or a component');
    }
  }
  for (const k of lengthConstants(scoped))
    add('const', k.crate, k.file, k.index, 'a token, or a named value in kira-ui/src/scale.rs');
  return sites;
}

export const metricKey = (s: Pick<Site, 'kind' | 'crate'>): string => `${s.kind}/${s.crate}`;

/** The own-look rate of each screen crate, with the sites behind it. */
export function ownLook(crates: readonly Crate[]): Map<string, { rate: number; sites: OwnSite[] }> {
  const shared = sharedExports(crates);
  return new Map(
    crates.filter(isScreen).map((c) => {
      const sites: OwnSite[] = [];
      const rate = ownRate(crateShare(c, shared, sites));
      return [c.name, { rate, sites }];
    }),
  );
}

const BASELINE = join(ROOT, 'scripts', 'checks', 'baselines', 'gpui-style.json');

/** Files changed since the baseline was written, so a new site prints before the old ones. */
function changedSinceBaseline(): Set<string> {
  if (!existsSync(BASELINE)) return new Set();
  try {
    const { base } = readJson<Baseline>(BASELINE);
    const changed = git(['diff', '--name-only', '-z', base]);
    const added = git(['ls-files', '-z', '--others', '--exclude-standard']);
    return new Set(`${changed}${added}`.split('\0').filter(Boolean));
  } catch {
    // A shallow or rebased checkout lacks the commit; only the order suffers.
    return new Set();
  }
}

async function main(): Promise<number> {
  return runRatchet({
    name: 'lint:gpui-style',
    baselinePath: BASELINE,
    measure: async () => {
      const crates = await loadCrates();
      const tokens = lengthTokens(readFileSync(join(ROOT, TOKENS), 'utf8'));
      const sites = styleSites(crates, tokens);
      const metrics: Metrics = {};
      for (const s of sites) metrics[metricKey(s)] = (metrics[metricKey(s)] ?? 0) + 1;
      const owned = ownLook(crates);
      for (const [name, { rate }] of owned) metrics[`own/${name}`] = rate;
      const detail = (key: string) => {
        const own = key.startsWith('own/') ? owned.get(key.slice('own/'.length)) : undefined;
        if (own) return own.sites.map((s) => `${s.file}:${s.line}: ${s.text}  -> a component`);
        const changed = changedSinceBaseline();
        return sites
          .filter((s) => metricKey(s) === key)
          .sort((a, b) => Number(changed.has(b.file)) - Number(changed.has(a.file)))
          .map((s) => `${s.file}:${s.line}: ${s.text}  -> ${s.hint}`);
      };
      return { metrics, detail, info: [summary(total(screenShares(crates).values()))] };
    },
  });
}

if (import.meta.main) process.exit(await main());
