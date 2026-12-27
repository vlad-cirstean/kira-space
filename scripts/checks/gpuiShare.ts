#!/usr/bin/env bun
/**
 * Component share of the GPUI screens. Usage: bun scripts/checks/gpuiShare.ts
 * Screens are the `slice` and `app` crates, and `kira-review` and `kira-core` for their views.
 * Shared owners are `kira-ui` and the `core` and `widget` layers. A shared site calls an element
 * constructor an owner exports. A hand-styled site is a `div`, `canvas`, `svg`, `img` or
 * `uniform_list` with a style call on its chain, counted as layout only or as own look. A shared
 * call that restyles its component on the chain is own look, not shared. A call of a local value
 * counts as nothing. Look set on an element no counted call starts is own look.
 * Share = shared / (shared + hand-styled).
 * `row`, `column`, `spacer`, `h_flex` and `v_flex` count only once their chain adds a look; `grow`
 * is a content box and counts as layout, and so is a gapless row or column around one child. The
 * other rows and columns are neutral: they are printed apart, with the share that counting them as
 * layout would give. A bare name resolves through the file's imports, else to the crate's own free
 * function; `h_flex` and `v_flex` of `gpui_component` are layout helpers. A `kira_x::` name the
 * crate `kira-x` defines itself, `kira-x` being no owner, is not shared. A look set later on the
 * `let` a call is bound to counts as set on the call.
 */
import {
  type Crate,
  chain,
  closing,
  type Link,
  lineAt,
  loadCrates,
  type SourceFile,
  statementEnd,
} from './gpuiSource';

const SCREEN_LAYERS = new Set(['slice', 'app']);
const OWNER_LAYERS = new Set(['core', 'widget']);
export const UI_CRATE = 'kira-ui';

const LAYOUT =
  /^(?:flex(?:_\w+)?|grid(?:_\w+)?|block|hidden|visible|invisible|absolute|relative|(?:items|justify|content|self|min|max|overflow|whitespace|aspect|col)_\w+|row_(?:start|end|span)\w*|gap(?:_\w+)?|[pm][trblxy]?(?:_\w+)?|[wh](?:_\w+)?|size(?:_\w+)?|(?:top|left|right|bottom|inset)(?:_\w+)?|z_index|truncated|control_height(?:_lg)?|pad(?:_[xy])?|gap_by|tall|wide|square)$/;
const LOOK =
  /^(?:bg|border(?:_\w+)?|rounded(?:_\w+)?|shadow(?:_\w+)?|text_\w+|font(?:_\w+)?|opacity|cursor(?:_\w+)?|medium|semibold|italic|underline|line_(?:through|height|clamp)|hover|active|group_hover|focus(?:_visible|_ring)?|radius(?:_sm)?|edge|round)$/;
/** Setters of `KiraStyle` and `Surface` that draw a surface, a rule or a weight. */
const SURFACE =
  /^(?:floating_surface|dialog_surface|scrim|section_head|rule_\w+|framed(?:_thick)?|bold)$/;
/** Links whose arguments never style the chain's own element. */
const OTHER_ELEMENT = /^(?:child|children|tooltip|on_\w+)$/;

export type Look = 'none' | 'layout' | 'own';

/** What the style calls of a chain add, closures such as `.when(..)` included. */
export function chainLook(code: string, links: readonly Link[]): Look {
  let look: Look = 'none';
  const add = (name: string) => {
    if (LOOK.test(name) || SURFACE.test(name)) look = 'own';
    else if (look === 'none' && LAYOUT.test(name)) look = 'layout';
  };
  for (const { name, args } of links) {
    add(name);
    if (OTHER_ELEMENT.test(name)) continue;
    const inner = /\.\s*(\w+)\s*\(/g;
    const text = code.slice(...args);
    for (let m = inner.exec(text); m; m = inner.exec(text)) {
      if (OTHER_ELEMENT.test(m[1])) inner.lastIndex = closing(text, inner.lastIndex - 1);
      else add(m[1]);
    }
  }
  return look;
}

/**
 * GPUI style setters that overrule a component's look. A component's own setters (`.active(..)`,
 * `.font_data()`) are variants, not overrides.
 */
const RESTYLE =
  /^(?:bg|border(?:_\w+)?|rounded(?:_\w+)?|shadow(?:_\w+)?|text_(?:color|size|bg|2xs|xs|sm|base|lg|xl|2xl|3xl|decoration_\w+)|font|font_family|font_weight|medium|semibold|opacity|italic|underline|line_(?:through|height))$/;
/** Press wrappers that are boxes to style: hand-styled with a look, but no component overruled. */
const BOXES = new Set(['pressable']);
/** Links whose closure styles the element they are on. */
const SAME_ELEMENT = /^(?:when\w*|map|hover|active|group_hover|focus(?:_visible)?)$/;

/** The words of `kira-ui` that stand back: each has its size, so setting one overrules it. */
const QUIET = new Set(['muted', 'muted_sm', 'hint', 'note', 'toned', 'data_text']);

function restyles(code: string, links: readonly Link[], word: string): boolean {
  const over = (setter: string) =>
    RESTYLE.test(setter) || SURFACE.test(setter) || (setter === 'text_scale' && QUIET.has(word));
  return links.some(
    ({ name, args }) =>
      over(name) ||
      (SAME_ELEMENT.test(name) &&
        [...code.slice(...args).matchAll(/\.\s*(\w+)\s*\(/g)].some((m) => over(m[1]))),
  );
}

const NEUTRAL = new Set(['mark', 'text', 'tooltip_card']);
/** Layout helpers of `kira-ui`: hand-styled only once a chain adds a look. */
const LAYOUT_HELPER = new Set(['row', 'column', 'spacer', 'grow']);
/** The same helpers of `gpui_component`, which `row` and `column` wrap. */
const LIBRARY_HELPER = new Set(['h_flex', 'v_flex']);
/** The helpers that are a plain box once they hold one child and no gap. */
const BOXING = new Set(['row', 'column', 'h_flex', 'v_flex']);
const NO_GAP = /^\(\s*(?:(?:\w+::)*Space::S0)?\s*\)$/;

/** Whether the call is a `row` or `column` that only boxes its one child. */
function boxesOne(code: string, name: string, call: RegExpExecArray, links: readonly Link[]) {
  if (!BOXING.has(name)) return false;
  const open = call.index + call[0].length - 1;
  if (!NO_GAP.test(code.slice(open, closing(code, open)))) return false;
  const added = links.flatMap((link) =>
    /^child(?:ren)?$/.test(link.name)
      ? [link.name]
      : SAME_ELEMENT.test(link.name)
        ? [...code.slice(...link.args).matchAll(/\.\s*(child(?:ren)?)\s*\(/g)].map((m) => m[1])
        : [],
  );
  return added.length === 1 && added[0] === 'child';
}

const ELEMENT_RETURN = /\b(?:impl\s+(?:\w+::)*(?:Into)?Element|AnyElement|Div|Stateful)\b/;
const ELEMENT_IMPL =
  /\bimpl(?:<[^>]*>)?\s+(?:\w+::)*(?:Render|RenderOnce|IntoElement|Element)\s+for\s+(\w+)/g;
const ELEMENT_DERIVE =
  /#\[derive\([^)]*\bIntoElement\b[^)]*\)\]\s*(?:#\[[^\]]*\]\s*)*(?:pub(?:\([^)]*\))?\s+)?struct\s+(\w+)/g;
/** A builder drawn by its own `element()`, as `QueryView`. */
const ELEMENT_BUILDER =
  /^impl(?:<[^>]*>)?\s+(\w+)(?:<[^>]*>)?\s*\{(?:(?!^\})[\s\S])*?\bpub fn element\(self\) -> AnyElement\b/gm;
/** A builder passed to `children`, as `ErrorAlert`. */
const ELEMENT_ITERATOR =
  /^impl\s+IntoIterator\s+for\s+(\w+)\s*\{\s*type\s+Item\s*=\s*(?:Alert|AnyElement)\s*;/gm;
const FREE_FN = /^pub\s+(?:const\s+)?fn\s+(\w+)/gm;
const INHERENT_IMPL = /^impl(?:<[^>]*>)?\s+(\w+)(?:<[^>]*>)?\s*\{/gm;
const ASSOC_FN = /\bpub\s+(?:const\s+)?fn\s+(\w+)/g;

export interface Shared {
  /** Free element constructors. */
  free: Set<string>;
  /** `Type::fn` constructors of element types. */
  assoc: Set<string>;
  /** Exports of `kira-ui` that are layout, not components. */
  layout: Set<string>;
  /** Functions and types of the crates that own nothing shared, by crate as a path writes it. */
  foreign: Map<string, Set<string>>;
}

/** The return type written after the parameter list of the `fn` named just before `from`. */
function returnType(code: string, from: number): string {
  const open = code.indexOf('(', from);
  const after = closing(code, open);
  const body = /[{;]/g;
  body.lastIndex = after;
  return code.slice(after, body.exec(code)?.index ?? after);
}

export function sharedExports(crates: readonly Crate[]): Shared {
  const owners = crates.filter((c) => c.name === UI_CRATE || OWNER_LAYERS.has(c.layer));
  const files = owners.flatMap((c) => c.files);
  const types = new Set(
    files.flatMap((f) =>
      [ELEMENT_IMPL, ELEMENT_DERIVE, ELEMENT_BUILDER, ELEMENT_ITERATOR].flatMap((re) =>
        [...f.code.matchAll(re)].map((m) => m[1]),
      ),
    ),
  );
  const foreign = new Map(
    crates
      .filter((c) => !owners.includes(c))
      .map((c) => {
        const { free, types } = localNames(c);
        return [c.name.replaceAll('-', '_'), new Set([...free, ...types])];
      }),
  );
  const shared: Shared = { free: new Set(), assoc: new Set(), layout: new Set(), foreign };
  for (const { path, code } of files) {
    for (const m of code.matchAll(FREE_FN)) {
      const ret = returnType(code, m.index + m[0].length);
      const named = /->\s*(?:\w+::)*(\w+)/.exec(ret)?.[1] ?? '';
      if (!ELEMENT_RETURN.test(ret) && !types.has(named)) continue;
      // Marks only record; a wrapper of them adds no look.
      if (/\/kira-ui\/src\/mark(?:\.rs|\/)/.test(path)) NEUTRAL.add(m[1]);
      else if (LAYOUT_HELPER.has(m[1]) && path.includes('/kira-ui/')) shared.layout.add(m[1]);
      else shared.free.add(m[1]);
    }
    for (const m of code.matchAll(INHERENT_IMPL)) {
      if (!types.has(m[1])) continue;
      const open = m.index + m[0].length - 1;
      const block = code.slice(open, closing(code, open));
      for (const f of block.matchAll(ASSOC_FN)) {
        const ret = returnType(block, f.index + f[0].length);
        if (new RegExp(`->\\s*(?:Self|${m[1]})\\b`).test(ret)) shared.assoc.add(`${m[1]}::${f[1]}`);
      }
    }
  }
  return shared;
}

/**
 * Style setters as written on an element. A name other code also uses (`round()`, `self.font(..)`,
 * `rule_of(..)`) counts only in the setter's own shape.
 */
const SETTER =
  /(?<!\bself)(?<!\bpen)(?<!\bcx)\.\s*((?:bg|border(?:_\w+)?|rounded(?:_\w+)?|shadow(?:_\w+)?|text_(?:color|size|bg|2xs|xs|sm|base|lg|xl|2xl|3xl|decoration_\w+|scale)|font_family|font_weight|line_height|opacity)\s*\(|(?:semibold|italic|underline|line_through|radius(?:_sm)?|edge|floating_surface|dialog_surface|section_head|rule_(?:top|bottom|left|right)|framed(?:_thick)?|bold)\s*\(\s*\)|round\s*\(\s*Radius::)/g;

/** The `(` of each method call of the chain part `link` that styles the chain's own element. */
function ownParens(code: string, { name, args }: Link): number[] {
  const inner = SAME_ELEMENT.test(name)
    ? [...code.slice(...args).matchAll(/\.\s*\w+\s*\(/g)].map(
        (m) => args[0] + m.index + m[0].length - 1,
      )
    : [];
  return [args[0] - 1, ...inner];
}

/**
 * Look set on an element no counted call starts: the result of a local function or closure, or an
 * element passed in. Each such chain is one own-look site.
 */
function unfollowed(code: string, followed: Set<number>): number[] {
  const sites: number[] = [];
  for (const m of code.matchAll(SETTER)) {
    const paren = code.indexOf('(', m.index);
    if (followed.has(paren)) continue;
    sites.push(m.index);
    for (const link of chain(code, closing(code, paren)))
      for (const at of ownParens(code, link)) followed.add(at);
  }
  return sites;
}

export interface Share {
  shared: number;
  layout: number;
  own: number;
}

const CALL = /(?<![\w.])((?:\w+::)*)(\w+)\s*(?:::<[^()]*>)?\s*\(/g;
const RAW = new Set(['div', 'canvas', 'svg', 'img', 'uniform_list']);

const linksOf = (code: string, call: RegExpExecArray): Link[] =>
  chain(code, closing(code, call.index + call[0].length - 1));

/** The crate's own free functions and type names. */
export interface Local {
  free: Set<string>;
  types: Set<string>;
}

/** The names a file imports, each with the first segment of its path. */
export type Imports = ReadonlyMap<string, string>;

const USE = /\buse\s+(?:::)?([^;]+);/g;

/** Adds the names of one `use` tree, whose path so far starts at `root`. */
function useTree(tree: string, root: string, into: Map<string, string>, parent = ''): void {
  const brace = tree.indexOf('{');
  const head = (brace < 0 ? tree : tree.slice(0, brace)).split(/\bas\b/);
  const path = head[0]
    .split('::')
    .map((p) => p.trim())
    .filter(Boolean);
  const top = root || (path[0] ?? '');
  const last = path.at(-1) ?? parent;
  if (brace < 0) {
    const name = head[1]?.trim() ?? (last === 'self' ? parent : last);
    if (name && name !== '*') into.set(name, top);
    return;
  }
  let depth = 0;
  let from = brace + 1;
  for (let i = from; i < tree.length; i++) {
    if (tree[i] === '{') depth++;
    else if (tree[i] === '}' && depth > 0) depth--;
    else if (depth === 0 && (tree[i] === ',' || tree[i] === '}')) {
      const item = tree.slice(from, i).trim();
      if (item) useTree(item, top, into, last);
      from = i + 1;
      if (tree[i] === '}') return;
    }
  }
}

export function fileImports(code: string): Imports {
  const names = new Map<string, string>();
  for (const m of code.matchAll(USE)) useTree(m[1], '', names);
  return names;
}

const EXTERNAL = new Set(['std', 'gpui', 'gpui_component']);

/**
 * Whether the name a call writes, `path` before it, is the crate's own and not a shared one. A
 * `crate::` import of a name the crate does not define is a re-export of a shared one.
 */
function isLocal(
  path: string,
  name: string,
  own: Set<string>,
  imports: Imports,
  shared: Shared,
): boolean {
  const first = path.split('::')[0] || name;
  const root = imports.get(first) ?? first;
  if (root.startsWith('kira_')) return shared.foreign.get(root)?.has(name) ?? false;
  return EXTERNAL.has(root) || own.has(name);
}

const BOUND = /\blet\s+(?:mut\s+)?(\w+)\s*(?::[^=;{}]+)?=\s*$/;

/** Index of the bracket that closes the block `from` stands in. */
function blockEnd(code: string, from: number): number {
  for (let i = from; i < code.length; i++) {
    if ('([{'.includes(code[i])) i = closing(code, i) - 1;
    else if (')]}'.includes(code[i])) return i;
  }
  return code.length;
}

/**
 * The chains written later on the `let` the call at `index` starts. A new `let` of the name ends
 * them, unless it is built from the old one.
 */
function laterLinks(code: string, index: number): Link[] {
  const name = BOUND.exec(code.slice(Math.max(0, index - 200), index))?.[1];
  if (!name || name === '_') return [];
  const from = statementEnd(code, index);
  const scope = code.slice(0, blockEnd(code, from));
  const uses = new RegExp(`\\blet\\s+(?:mut\\s+)?${name}\\b|(?<![\\w.])${name}(?=\\s*\\.)`, 'g');
  const reads = new RegExp(`=[\\s\\S]*?(?<![\\w.])${name}\\b`);
  uses.lastIndex = from;
  const links: Link[] = [];
  for (let m = uses.exec(scope); m; m = uses.exec(scope)) {
    if (!m[0].startsWith('let')) links.push(...chain(scope, m.index + name.length));
    else if (!reads.test(scope.slice(uses.lastIndex, statementEnd(scope, uses.lastIndex)))) break;
  }
  return links;
}

/**
 * Whether `name` at `index` is a local value, so the call is of a closure and no shared function:
 * a `let`, an `if let Some(..)` or an `Fn` parameter in scope.
 */
function isClosure(code: string, name: string, index: number): boolean {
  const bound = new RegExp(
    `\\blet\\s+(?:(?:mut\\s+)?${name}\\b|Some\\(\\s*(?:mut\\s+)?${name}\\s*\\))\\s*(?::[^=;{}]+)?=` +
      `|\\b${name}\\s*:\\s*(?:&\\s*(?:'\\w+\\s+)?(?:mut\\s+)?)?(?:(?:impl|dyn)\\s+|(?:Rc|Box|Arc)<dyn\\s+)Fn(?:Mut|Once)?\\b`,
    'g',
  );
  const within = (open: number) => open >= 0 && open < index && index < closing(code, open);
  return [...code.matchAll(bound)].some((m) => {
    if (m.index >= index) return false;
    // A parameter or an `if let` is in scope in the block that follows.
    if (!m[0].startsWith('let')) return within(code.indexOf('{', blockEnd(code, m.index)));
    const from = statementEnd(code, m.index);
    if (/\b(?:if|while)\s+$/.test(code.slice(Math.max(0, m.index - 8), m.index)))
      return within(code.indexOf('{', m.index + m[0].length));
    return from < index && index < blockEnd(code, from);
  });
}

/** What one call of a screen counts as. `follow` reads the later chains of its `let` too. */
function siteKind(
  code: string,
  call: RegExpExecArray,
  shared: Shared,
  local: Local,
  imports: Imports,
  follow = true,
): keyof Share | 'neutral' | undefined {
  const [, path, name] = call;
  if (/\bfn\s+$/.test(code.slice(Math.max(0, call.index - 8), call.index))) return;
  // A closure's look and elements count where it is written, never where it is called.
  if (!path && isClosure(code, name, call.index)) return;
  const type = /(\w+)::$/.exec(path)?.[1];
  const later = () => (follow ? laterLinks(code, call.index) : []);
  const reused = (): keyof Share =>
    restyles(code, [...linksOf(code, call), ...later()], name) ? 'own' : 'shared';
  if (type && /^[A-Z]/.test(type))
    return shared.assoc.has(`${type}::${name}`) && !isLocal('', type, local.types, imports, shared)
      ? reused()
      : undefined;
  const look = (): Look =>
    chainLook(code, later()) === 'own' ? 'own' : chainLook(code, linksOf(code, call));
  if (RAW.has(name)) {
    const added = look();
    return added === 'none' ? undefined : added;
  }
  // A crate's own function shadows a shared one of the same name. The library's `h_flex` and
  // `v_flex` are no local names, though the library is external.
  const first = path.split('::')[0] || name;
  const library = LIBRARY_HELPER.has(name) && (imports.get(first) ?? first) === 'gpui_component';
  if (!library && isLocal(path, name, local.free, imports, shared)) return;
  if (shared.layout.has(name) || LIBRARY_HELPER.has(name)) {
    if (look() === 'own') return 'own';
    if (name === 'grow' || boxesOne(code, name, call, linksOf(code, call))) return 'layout';
    return BOXING.has(name) ? 'neutral' : undefined;
  }
  return shared.free.has(name) && !NEUTRAL.has(name) ? reused() : undefined;
}

export interface OwnSite {
  file: string;
  line: number;
  text: string;
}

const METHOD_BLOCK = /^[ \t]*(?:pub(?:\([^)]*\))?\s+)?(?:unsafe\s+)?(?:impl|trait)\b[^;{]*\{/gm;

/** `code` without the bodies of `impl` and `trait` blocks, whose functions are no bare names. */
function withoutMethods(code: string): string {
  let out = '';
  let from = 0;
  for (const m of code.matchAll(METHOD_BLOCK)) {
    if (m.index < from) continue;
    out += code.slice(from, m.index);
    from = closing(code, m.index + m[0].length - 1);
  }
  return out + code.slice(from);
}

const localNames = (crate: Crate): Local => {
  const all = crate.files.map((f) => f.code).join('\n');
  const names = (code: string, re: RegExp) => new Set([...code.matchAll(re)].map((m) => m[1]));
  return {
    free: names(withoutMethods(all), /\bfn\s+(\w+)/g),
    types: names(all, /\b(?:struct|enum)\s+(\w+)/g),
  };
};

/** What a share leaves out. `ownSites` collects where the own look of a crate stands. */
export interface Notes {
  ownSites?: OwnSite[];
  /** Rows and columns counted in no column. */
  neutral?: number;
}

export function crateShare(crate: Crate, shared: Shared, notes: Notes = {}): Share {
  const count: Share = { shared: 0, layout: 0, own: 0 };
  const local = localNames(crate);
  for (const { path, code, lines } of crate.files) {
    const imports = fileImports(code);
    const followed = new Set<number>();
    const own = (index: number) => {
      const line = lineAt(code, index);
      notes.ownSites?.push({ file: path, line, text: lines[line - 1].trim() });
    };
    for (const call of code.matchAll(CALL)) {
      const kind = siteKind(code, call, shared, local, imports);
      if (!kind) continue;
      const links = [...linksOf(code, call), ...laterLinks(code, call.index)];
      for (const link of links) for (const at of ownParens(code, link)) followed.add(at);
      if (kind === 'neutral') notes.neutral = (notes.neutral ?? 0) + 1;
      else count[kind]++;
      if (kind === 'own') own(call.index);
    }
    for (const index of unfollowed(code, followed)) {
      count.own++;
      own(index);
    }
  }
  return count;
}

/** Calls of a shared component that restyle it on the chain, or with `follow` on its `let` too. */
export function restyledCalls(
  crate: Crate,
  shared: Shared,
  follow = false,
): { file: SourceFile; index: number }[] {
  const local = localNames(crate);
  return crate.files.flatMap((file) => {
    const imports = fileImports(file.code);
    return [...file.code.matchAll(CALL)].flatMap((call) => {
      const [, path, name] = call;
      const type = /(\w+)::$/.exec(path)?.[1];
      const component =
        type && /^[A-Z]/.test(type)
          ? shared.assoc.has(`${type}::${name}`)
          : shared.free.has(name) && !RAW.has(name) && !BOXES.has(name);
      return component && siteKind(file.code, call, shared, local, imports, follow) === 'own'
        ? [{ file, index: call.index }]
        : [];
    });
  });
}

export const isScreen = (crate: Crate): boolean => SCREEN_LAYERS.has(crate.layer);

/** Shared owners that draw views of their own: the share counts them beside the screens. */
const VIEW_OWNERS = new Set(['kira-review', 'kira-core']);

export const screensOf = (crates: readonly Crate[]): Crate[] =>
  crates.filter((c) => isScreen(c) || VIEW_OWNERS.has(c.name));

/** Own-look parts per thousand a screen may have: a component share of 90 % (`floorExcess`). */
const OWN_LIMIT = 100;

/** Own-look sites of a share, in parts per thousand of the shared and own-look sites. */
export const ownRate = (s: Share): number =>
  s.shared + s.own === 0 ? 0 : Math.round((1000 * s.own) / (s.shared + s.own));

/** Parts per thousand a share stands under the 90 % floor. */
export const floorExcess = (s: Share): number => Math.max(0, ownRate(s) - OWN_LIMIT);

export function screenShares(crates: readonly Crate[]): Map<string, Share> {
  const shared = sharedExports(crates);
  return new Map(screensOf(crates).map((c) => [c.name, crateShare(c, shared)]));
}

export function total(shares: Iterable<Share>): Share {
  const sum: Share = { shared: 0, layout: 0, own: 0 };
  for (const s of shares) {
    sum.shared += s.shared;
    sum.layout += s.layout;
    sum.own += s.own;
  }
  return sum;
}

const percent = (part: number, whole: number) =>
  whole === 0 ? '100.0' : ((100 * part) / whole).toFixed(1);

export const summary = (s: Share): string =>
  `component share ${percent(s.shared, s.shared + s.layout + s.own)} % ` +
  `(${percent(s.shared, s.shared + s.own)} % without layout-only), ` +
  `shared ${s.shared}, layout only ${s.layout}, own look ${s.own}`;

async function main(): Promise<number> {
  const crates = await loadCrates();
  const shared = sharedExports(crates);
  const row = (name: string, s: Share, neutral: number) =>
    [
      name.padEnd(20),
      String(s.shared).padStart(7),
      String(s.layout).padStart(12),
      String(s.own).padStart(9),
      `${percent(s.shared, s.shared + s.layout + s.own)} %`.padStart(8),
      `${percent(s.shared, s.shared + s.own)} %`.padStart(14),
      String(neutral).padStart(9),
      `${percent(s.shared, s.shared + s.layout + s.own + neutral)} %`.padStart(14),
    ].join('');
  console.log(
    'crate                shared layout only own look   share without layout  row/col  with row/col',
  );
  const shares: Share[] = [];
  let neutral = 0;
  // Rows keep the workspace member order.
  for (const crate of screensOf(crates)) {
    const notes: Notes = {};
    const share = crateShare(crate, shared, notes);
    shares.push(share);
    neutral += notes.neutral ?? 0;
    console.log(row(crate.name, share, notes.neutral ?? 0));
  }
  console.log(row('total', total(shares), neutral));
  return 0;
}

if (import.meta.main) process.exit(await main());
