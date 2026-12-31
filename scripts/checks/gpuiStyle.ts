#!/usr/bin/env bun
/**
 * GPUI style guard, lower-only per crate. Usage: bun run lint:gpui-style [--update]
 * Counts hand-typed values in non-test code of screens, `core`, `widget` and `kira-ui`:
 *
 * - `px`: `px(<n>)` and `rems(<n>)`, zero skipped.
 * - `const`: `f32` and `Pixels` constants that reach a length.
 * - `step`: numeric style steps.
 * - `num`: any other typed number that ends up in a style: inside an expression in a length, given
 *   bare to a style setter, held in a `let` a style reads, or in a constant only a setter reads or
 *   that holds several. Arithmetic (see `arithmetic`) is no value.
 * - `preset`: library size names (`rounded_sm`, `border_1`, `shadow_md`, `text_xs`, font weights).
 * - `weight`: a typed number as a font weight (`weight: 500`, `FontWeight(600.)`).
 * - `shape`: a shape picked by name outside `kira-ui`: `rounded_full`, `h_px`, `w_px`,
 *   `border_dashed`.
 * - `font`: typed `font_family("..")` names. `mono`: the theme's font read in place of a named one.
 * - `override`: a `kira-ui`, `core` or `widget` component restyled on its chain, outside `kira-ui`.
 * - `override-let`: the same restyle written later on the component's `let`.
 * - `token`: `px(lengths::..)` in a screen, where the scales of `kira-ui` belong.
 * - `colour`: a raw colour: `rgb`, `rgba`, `hsla`, a named gpui colour, an `Hsla`/`Rgba` literal, a
 *   six or eight digit hex number or a `"#.."` string.
 * - `alpha`: a typed transparency in `tint`, `faded`, `opacity`, `alpha` or `fade_out`.
 * - `literal`: any other typed non-zero float in a screen, `kira-core` or `kira-review`,
 *   arithmetic left out, so a size passed indirectly (an argument, array, match arm or unread
 *   constant) counts.
 * - `look`: each screen's own-look sites in parts per thousand of its shared and own-look sites.
 * - `own-look`: each screen's own-look sites, counted. Target 0.
 * - `floor`: how far a screen's `look` stands above 100 (under a 90 % component share). A screen
 *   without an entry is held to 90 %; an entry goes away once the screen reaches it.
 *
 * The hand-built block kinds of gpuiBlocks.ts share the baseline.
 *
 * `kira-ui/src/scale.rs` is the only place that may name values: there is no comment escape.
 * The component share (gpuiShare.ts) is reported beside them.
 */
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { git, ROOT, readJson } from '../dedup/config';
import { type BlockKind, blockSites } from './gpuiBlocks';
import { exceptions } from './gpuiExceptions';
import {
  crateShare,
  floorExcess,
  isScreen,
  type OwnSite,
  ownRate,
  restyledCalls,
  type Share,
  type Shared,
  screenShares,
  screensOf,
  sharedExports,
  summary,
  total,
  UI_CRATE,
} from './gpuiShare';
import {
  type Crate,
  closing,
  lineAt,
  loadCrates,
  type SourceFile,
  statementEnd,
} from './gpuiSource';
import { type Baseline, type Metrics, runRatchet } from './ratchet';

const SCOPE = new Set(['slice', 'app', 'core', 'widget']);
const SCALE = '/kira-ui/src/scale.rs';
const TOKENS = 'packages/theme/src/tokens.css';

export type Kind =
  | 'px'
  | 'const'
  | 'step'
  | 'num'
  | 'preset'
  | 'weight'
  | 'shape'
  | 'font'
  | 'mono'
  | 'override'
  | 'override-let'
  | 'token'
  | 'colour'
  | 'alpha'
  | 'literal'
  | BlockKind;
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
const CONST =
  /\bconst\s+([A-Z_][A-Z0-9_]*)\s*:\s*(f32|Pixels|\([^=;]*\b(?:f32|Pixels)\b[^=;]*\)|\[\s*(?:f32|Pixels)\s*;[^\]]*\])\s*=\s*([^;]*);/g;
const PRESET =
  /(?:\.|::)(?:rounded(?:_(?:t|b|l|r|tl|tr|bl|br))?_(?:2xs|xs|sm|md|lg|xl|2xl|3xl)|border(?:_[trblxy])?_[1-9]\d*|shadow_(?:2xs|xs|sm|md|lg|xl|2xl)|text_(?:2xs|xs|sm|base|lg|xl|2xl|3xl)|font_(?:thin|extralight|light|normal|medium|semibold|bold|extrabold|black))\b|\bfont_weight\(\s*(?:gpui::)?FontWeight::/g;
const WEIGHT = /(?:(?<![\w.])weight:[^,;\n]*?|\bFontWeight\(\s*)(?<![\w.])[1-9]00(?![\d_])/g;
const SHAPE = /(?:\.|::)(?:rounded_full|h_px|w_px|border_dashed)\s*\(/g;
const THEME_FONT = /\btheme(?:\(\))?\s*\.\s*(?:mono_)?font_family\b/g;
/** Calls whose arguments are lengths. */
const LENGTH_CALL =
  /(?:(?<![\w.])(?:px|rems)|\.(?:(?:p|m)[trblxy]?|gap(?:_[xy])?|[wh]|size|(?:min|max)_(?:w|h|size)|top|left|right|bottom|inset|rounded\w*))\s*\(/g;
/** `LENGTH_CALL` and the other setters that take a style number. */
const STYLE_CALL = new RegExp(
  `${LENGTH_CALL.source}|\\.(?:width|height|(?:min|max)_(?:width|height)|min_size|max_size|opacity|alpha|line_height|line_width|text_size|radius|indent)\\s*\\(`,
  'g',
);
const WHOLE_ARGUMENT = new RegExp(`(?:${STYLE_CALL.source})\\s*$`);
const NONZERO = /(?<![\w.])(?=[\d_.]*[1-9])\d[\d_]*(?:\.\d*)?/;
const NUMBER = new RegExp(NONZERO.source, 'g');
/** A lower-case name read as a value: no field, path or call. */
const VALUE = /(?<![\w.]|::)[a-z_]\w*\b(?!\s*(?:\(|::|!|:))/g;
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
  /** A tuple or array of lengths. */
  composite: boolean;
  init: string;
  reaches: boolean;
}

/** Constants of `crates` that hold a typed number and end up in a call of `calls`. */
function lengthConstants(crates: readonly Crate[], calls: RegExp): Constant[] {
  const all: Constant[] = crates.flatMap((c) =>
    c.files.flatMap((file) =>
      [...file.code.matchAll(CONST)].map((m) => ({
        name: m[1],
        file,
        crate: c.name,
        public: /\bpub\s+$/.test(file.code.slice(Math.max(0, m.index - 8), m.index)),
        index: m.index,
        pixels: m[2] === 'Pixels',
        composite: m[2] !== 'f32' && m[2] !== 'Pixels',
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
      for (const m of file.code.matchAll(calls)) {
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

/**
 * Numbers that are arithmetic, not a look: integers (indices and counts) unless one is a setter's
 * whole argument, halving
 * and doubling, percent scales, a `.max(1.0)` divide guard, a numerator of 1 and a full
 * `relative(1.)` or `opacity(1.)`.
 */
function arithmetic(code: string, from: number, to: number): boolean {
  const typed = code.slice(from, to);
  const before = code.slice(Math.max(0, from - 40), from);
  const after = code.slice(to, to + 40);
  if (!typed.includes('.') && !/^_?f32\b/.test(after))
    return !(WHOLE_ARGUMENT.test(before) && /^\s*\)/.test(after));
  const value = Number(typed.replaceAll('_', ''));
  if (value === 2 || value === 0.5)
    if (/[*/]\s*$/.test(before) || /^(?:_?f32)?\s*\*/.test(after)) return true;
  if (value === 100) return /(?:\/|\.clamp\([^()]*,)\s*$/.test(before);
  if (value !== 1) return false;
  return /(?:\.max|\brelative|\.opacity)\(\s*$/.test(before) || /^(?:_?f32)?\s*\//.test(after);
}

/** Positions of the typed numbers that reach a style call, plain `px(<n>)` ones left out. */
function typedNumbers(code: string): number[] {
  const found = new Set<number>();
  const plain = new Set(
    [...code.matchAll(PX)].map((m) => m.index + m[0].indexOf(m[1], m[0].indexOf('('))),
  );
  const seen = new Set<number>();
  /** Reads `code[from, to)`, then the `let` behind each name it reads, up to `scope`. */
  const read = (from: number, to: number, scope: number) => {
    const text = code.slice(from, to);
    for (const m of text.matchAll(NUMBER)) {
      const at = from + m.index;
      if (!plain.has(at) && !arithmetic(code, at, at + m[0].length)) found.add(at);
    }
    for (const [name] of text.matchAll(VALUE)) {
      const lets = new RegExp(
        `\\blet\\s+(?:(?:mut\\s+)?${name}\\b|\\([^)=;]*\\b${name}\\b[^)=;]*\\))\\s*(?::[^=;]+)?=(?!=)`,
        'g',
      );
      const last = [...code.slice(scope, from).matchAll(lets)].at(-1);
      if (!last) continue;
      const start = scope + last.index + last[0].length;
      if (seen.has(start)) continue;
      seen.add(start);
      read(start, statementEnd(code, start), scope);
    }
  };
  for (const m of code.matchAll(STYLE_CALL)) {
    const open = m.index + m[0].length - 1;
    const scope = [...code.slice(0, open).matchAll(/\bfn\s+\w+/g)].at(-1)?.index ?? 0;
    read(open, closing(code, open), scope);
  }
  return [...found].sort((a, b) => a - b);
}

const COLOUR =
  /(?<![\w.])(?<!\bfn )(?:(?:rgb|rgba|hsla)\((?=\s*\d)(?!\s*0x)|(?:red|green|blue|yellow|white|black)\(\)|0x(?:[0-9a-fA-F]{8}|[0-9a-fA-F]{6})(?![0-9a-fA-F_])|(?:Hsla|Rgba)\s*\{(?=\s*[hr]\s*[:,]))/g;
const HEX_STRING = /"#(?:[0-9a-fA-F]{8}|[0-9a-fA-F]{6}|[0-9a-fA-F]{3})"/g;
const ALPHA_CALL = /(?:(?<![\w.])(?<!\bfn )(?:tint|faded)|\.(?:opacity|alpha|fade_out))\(/g;
const FLOAT =
  /(?<![\w.])(?=[\d_.]*[1-9])(?:\d[\d_]*\.(?![.A-Za-z_])[\d_]*?(?=(?:_?f(?:32|64))?(?![\w]))|\d[\d_]*(?=_?f(?:32|64)\b))/g;

/** Where the last argument of the call opened at `open` starts. */
function lastArgument(code: string, open: number, end: number): number {
  let from = open + 1;
  for (let i = from; i < end - 1; i++) {
    if ('([{'.includes(code[i])) i = closing(code, i) - 1;
    else if (code[i] === ',' && /\S/.test(code.slice(i + 1, end - 1))) from = i + 1;
  }
  return from;
}

/** Typed transparencies: a number other than 1 in the alpha argument of a call. */
function alphaNumbers(code: string): number[] {
  return [...code.matchAll(ALPHA_CALL)].flatMap((m) => {
    const open = m.index + m[0].length - 1;
    const end = closing(code, open);
    const from = lastArgument(code, open, end);
    const typed = [...code.slice(from, end - 1).matchAll(NUMBER)];
    const found = typed.find((n) => Number(n[0].replaceAll('_', '')) !== 1);
    return found ? [from + found.index] : [];
  });
}

/** `"#rrggbb"` strings of the source, comments and tests left out: the mask keeps their quotes. */
function hexStrings(file: SourceFile): number[] {
  return [...file.lines.join('\n').matchAll(HEX_STRING)]
    .map((m) => m.index)
    .filter((i) => file.code[i] === '"' && file.code[i + 1] === ' ');
}

/** Factors of a unit conversion, a percent or a tolerance: no size when beside an operator. */
const FACTORS = new Set([1, 100, 1000, 1024, 60_000]);

function factor(code: string, from: number, to: number): boolean {
  if (!FACTORS.has(Number(code.slice(from, to).replaceAll('_', '')))) return false;
  return (
    /[*/+<>=-]\s*$/.test(code.slice(Math.max(0, from - 8), from)) ||
    /^(?:_?f(?:32|64))?\s*[*/+<>-]/.test(code.slice(to, to + 12))
  );
}

/** Typed floats that are neither arithmetic nor a factor. */
function literalIndexes(code: string): number[] {
  return [...code.matchAll(FLOAT)]
    .filter((m) => {
      const end = m.index + m[0].length;
      return !arithmetic(code, m.index, end) && !factor(code, m.index, end);
    })
    .map((m) => m.index);
}

const NAMED = 'a token, or a named value in kira-ui/src/scale.rs';
const NAMED_FONT = 'DATA_FONT, or a named font in kira-ui';
const NAMED_COLOUR = 'colours::, or a named colour in kira-ui';
const NAMED_ALPHA = 'a named alpha in kira-ui';

interface Hit {
  kind: Kind;
  index: number;
  hint: string;
}

/** The sites one file shows by itself; constants and restyled calls need the whole crate. */
function fileHits(code: string, token: (value: number) => string): Hit[] {
  const all = (kind: Kind, re: RegExp, hint: (m: RegExpMatchArray) => string): Hit[] =>
    [...code.matchAll(re)].map((m) => ({ kind, index: m.index ?? 0, hint: hint(m) }));
  const value = (m: RegExpMatchArray) => Number(m[1].replaceAll('_', ''));
  return [
    ...all('px', PX, (m) => (value(m) === 0 ? '' : token(value(m)))).filter((h) => h.hint),
    ...all('step', STEP, (m) => token(Number(m[1].replace('p', '.')) * 4)),
    ...all('font', FONT, () => NAMED_FONT),
    ...all('mono', THEME_FONT, () => NAMED_FONT),
    ...all('preset', PRESET, () => 'a component variant, or a named value in kira-ui'),
    ...all('weight', WEIGHT, () => 'a named weight in kira-ui'),
    ...typedNumbers(code).map((index): Hit => ({ kind: 'num', index, hint: NAMED })),
    ...all('colour', COLOUR, () => NAMED_COLOUR),
    ...alphaNumbers(code).map((index): Hit => ({ kind: 'alpha', index, hint: NAMED_ALPHA })),
  ];
}

/** Restyled components of a crate, on the chain or later on the `let`. */
function overrides(crate: Crate, shared: Shared) {
  const onChain = restyledCalls(crate, shared);
  const seen = new Set(onChain.map((r) => `${r.file.path}:${r.index}`));
  const later = restyledCalls(crate, shared, true).filter(
    (r) => !seen.has(`${r.file.path}:${r.index}`),
  );
  return [
    ...onChain.map((r) => ({ ...r, kind: 'override' as const })),
    ...later.map((r) => ({ ...r, kind: 'override-let' as const })),
  ];
}

/** Typed floats of screens and view owners, on lines no other size or alpha site stands on. */
function literals(screens: readonly Crate[], sites: readonly Site[]) {
  const shown = new Set(
    sites
      .filter((s) => ['px', 'const', 'num', 'alpha', 'weight'].includes(s.kind))
      .map((s) => `${s.file}:${s.line}`),
  );
  return screens.flatMap((c) =>
    c.files.flatMap((file) =>
      literalIndexes(file.code)
        .filter((i) => !shown.has(`${file.path}:${lineAt(file.code, i)}`))
        .map((index) => ({ crate: c.name, file, index })),
    ),
  );
}

export function styleSites(
  crates: readonly Crate[],
  tokens: ReadonlyMap<number, string[]> = new Map(),
): Site[] {
  const shared: Shared = sharedExports(crates);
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
      for (const { kind, index, hint } of fileHits(file.code, token))
        add(kind, c.name, file, index, hint);
      for (const index of hexStrings(file)) add('colour', c.name, file, index, NAMED_COLOUR);
      if (c.name !== UI_CRATE)
        for (const m of file.code.matchAll(SHAPE))
          add('shape', c.name, file, m.index, 'a component of kira-ui');
      if (!isScreen(c)) continue;
      for (const m of file.code.matchAll(TOKEN))
        add('token', c.name, file, m.index, 'a scale of kira-ui/src/scale.rs, or a component');
    }
    if (c.name === UI_CRATE) continue;
    for (const { kind, file, index } of overrides(c, shared))
      add(kind, c.name, file, index, 'a variant of the component, or layout on a wrapper');
  }
  const lengths = new Set(
    lengthConstants(scoped, LENGTH_CALL)
      .filter((k) => !k.composite)
      .map((k) => `${k.file.path}:${k.index}`),
  );
  for (const k of lengthConstants(scoped, STYLE_CALL))
    add(
      lengths.has(`${k.file.path}:${k.index}`) ? 'const' : 'num',
      k.crate,
      k.file,
      k.index,
      NAMED,
    );
  for (const { crate, file, index } of literals(screensOf(scoped), sites))
    add('literal', crate, file, index, NAMED);
  return sites;
}

export const metricKey = (s: Pick<Site, 'kind' | 'crate'>): string => `${s.kind}/${s.crate}`;

/** The own-look rate of each screen, with the sites behind it. */
export function ownLook(
  crates: readonly Crate[],
): Map<string, { rate: number; excess: number; sites: OwnSite[] }> {
  const shared = sharedExports(crates);
  return new Map(
    screensOf(crates).map((c) => {
      const sites: OwnSite[] = [];
      const share: Share = crateShare(c, shared, { ownSites: sites });
      return [c.name, { rate: ownRate(share), excess: floorExcess(share), sites }];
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
      const except = exceptions();
      const sites = [...styleSites(crates, tokens), ...blockSites(crates, except)];
      const stale = except.stale((id) => !id.startsWith('gpui-'));
      if (stale.length > 0) throw new Error(`exceptions match nothing: ${stale.join(', ')}`);
      const metrics: Metrics = {};
      for (const s of sites) metrics[metricKey(s)] = (metrics[metricKey(s)] ?? 0) + 1;
      const owned = ownLook(crates);
      for (const [name, { rate, excess, sites: looks }] of owned) {
        metrics[`look/${name}`] = rate;
        if (looks.length > 0) metrics[`own-look/${name}`] = looks.length;
        if (excess > 0) metrics[`floor/${name}`] = excess;
      }
      const detail = (key: string) => {
        const name = /^(?:look|own-look|floor)\/(.*)$/.exec(key)?.[1];
        const own = name ? owned.get(name) : undefined;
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
