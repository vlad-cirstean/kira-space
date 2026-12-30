/**
 * Hand-built forms, dialogs and lists of screen code, one site per occurrence. These read
 * structure a family cannot: an import path, a call's arguments, and what one dialog reaches inside
 * its crate. Sites join `gpuiStyle.ts`'s baseline; scope is the screen crates, the app, `kira-core`
 * and `kira-review`.
 *
 * - `library`: a `gpui_component` path outside the few types a screen holds.
 * - `draft-popover`: a `point_popover` with a form control in reach that never says what a
 *   dismissal does with it, by `draft(..)`.
 * - `form-submit`: a dialog with a form control in reach and neither `submits` nor `chorded`.
 * - `hand-submit`: a dialog primary button built by hand in a form, `primary_button` in a dialog
 *   that submits, or a popover form's Cancel outside `popover_footer`.
 * - `hand-label`: a text set beside a control without `field`.
 * - `bare-control`: a control of a dialog or popover that never goes into `field`.
 * - `hand-overlay`: a surface, scrim or anchored layer built by hand, an outside-press or
 *   hover-card listener, or a layer order. It also reads the widget crates, for the layering
 *   alone: `overlay/float.rs` owns it there.
 * - `error-words`: words coloured as an error by hand. `failure-words`: the sanctioned form,
 *   counted so it does not become the way round.
 * - `loading-words`: a `*_LOADING` message set as quiet text.
 * - `hand-press`: a press wired by hand. It and the three below also read the pressing widget
 *   crates; `controls/press.rs` owns them.
 * - `hand-state`: a hover, focus or pressed style set by hand. `panel/grip.rs` and `HoverActions`
 *   own their own.
 * - `hand-cursor`: a pointer cursor set by hand.
 * - `hand-role`: the role of a pressed thing stated by hand, outside `kira-ui`'s bases.
 * - `raw-list`: a list drawn by the library.
 * - `key-const`: a list key name held in a const.
 */
import type { Exception, exceptions } from './gpuiExceptions';
import { fileImports, isScreen } from './gpuiShare';
import { type Crate, chain, closing, lineAt, type SourceFile, statementEnd } from './gpuiSource';
import type { Site } from './gpuiStyle';

export type BlockKind =
  | 'library'
  | 'draft-popover'
  | 'form-submit'
  | 'hand-submit'
  | 'hand-label'
  | 'bare-control'
  | 'hand-overlay'
  | 'error-words'
  | 'failure-words'
  | 'loading-words'
  | 'hand-press'
  | 'hand-state'
  | 'hand-cursor'
  | 'hand-role'
  | 'raw-list'
  | 'key-const';

export type { Exception };

export const inBlockScope = (c: Crate): boolean =>
  isScreen(c) || c.name === 'kira-core' || c.name === 'kira-review';

/** The widget crates: they draw surfaces, and leave the layering to the float base. */
const WIDGET_CRATES = new Set([
  'kira-ui',
  'kira-terminal',
  'kira-editor',
  'kira-grid',
  'kira-graph',
  'kira-markdown',
]);
/** Widget crates that take presses; the others only draw. */
const PRESSING_CRATES = new Set(['kira-ui', 'kira-grid', 'kira-editor', 'kira-terminal']);
const PRESS_BASE = /\/kira-ui\/src\/controls\/press\.rs$/;
const GRIP_BASE = /\/kira-ui\/src\/panel\/grip\.rs$/;
const FLOAT_BASE = /\/kira-ui\/src\/overlay\/float\.rs$/;

interface Fn {
  name: string;
  file: SourceFile;
  /** The `impl` or `trait` type the function is in. */
  owner: string | undefined;
  /** The `fn` keyword, and the body's braces as `[open, end)`. */
  start: number;
  open: number;
  end: number;
}

interface CrateIndex {
  crate: Crate;
  fns: Fn[];
  byName: Map<string, Fn[]>;
  /** `Type.field` to the entity type it holds. */
  entities: Map<string, string>;
}

const IMPL = /^[ \t]*(?:pub(?:\([^)]*\))?\s+)?(?:unsafe\s+)?impl\b([^{;]*)\{/gm;
const FN = /\bfn\s+(\w+)/g;

function implRanges(code: string): { owner: string; from: number; to: number }[] {
  return [...code.matchAll(IMPL)].map((m) => {
    const head = m[1].replace(/<(?:[^<>]|<(?:[^<>]|<[^<>]*>)*>)*>/g, ' ');
    const target = head.split(/\bfor\b/).at(-1) ?? head;
    const owner = /^\s*(?:&\s*)?(?:\w+::)*(\w+)/.exec(target)?.[1] ?? '';
    const open = m.index + m[0].length - 1;
    return { owner, from: open, to: closing(code, open) };
  });
}

function functions(file: SourceFile): Fn[] {
  const { code } = file;
  const impls = implRanges(code);
  return [...code.matchAll(FN)].flatMap((m) => {
    let i = m.index + m[0].length;
    for (; i < code.length && code[i] !== '{' && code[i] !== ';'; i++)
      if (code[i] === '(' || code[i] === '[') i = closing(code, i) - 1;
    if (code[i] !== '{') return [];
    const owner = impls.filter((r) => r.from < m.index && m.index < r.to).at(-1)?.owner;
    return [{ name: m[1], file, owner, start: m.index, open: i, end: closing(code, i) }];
  });
}

const STRUCT = /\bstruct\s+(\w+)[^;{(]*\{/g;
const ENTITY_FIELD = /\b(\w+)\s*:\s*(?:Option<\s*)?Entity<\s*(\w+)/g;

function indexCrate(crate: Crate): CrateIndex {
  const fns = crate.files.flatMap(functions);
  const byName = new Map<string, Fn[]>();
  for (const f of fns) byName.set(f.name, [...(byName.get(f.name) ?? []), f]);
  const entities = new Map<string, string>();
  for (const { code } of crate.files)
    for (const s of code.matchAll(STRUCT)) {
      const open = s.index + s[0].length - 1;
      for (const f of code.slice(open, closing(code, open)).matchAll(ENTITY_FIELD))
        entities.set(`${s[1]}.${f[1]}`, f[2]);
    }
  return { crate, fns, byName, entities };
}

const body = (f: Fn): string => f.file.code.slice(f.open, f.end);
const signature = (f: Fn): string => f.file.code.slice(f.start, f.open);

/** The innermost function around `index`. */
const enclosing = (index: CrateIndex, file: SourceFile, at: number): Fn | undefined =>
  index.fns.filter((f) => f.file === file && f.start <= at && at < f.end).at(-1);

/** `self.name(`, `Self::name`, `Type::name(`, `module::name(` and `name(`: never `other.name(`. */
const CALL =
  /(?<![\w]|(?<!\}\s*)\.)(?:((?:\w+(?:::|\.))*))(\w+)\s*(?:::<[^()]*>)?\s*(?=\()|\bSelf::(\w+)\b/g;

function callees(index: CrateIndex, from: Fn): Fn[] {
  const out: Fn[] = [];
  const text = body(from);
  for (const m of text.matchAll(CALL)) {
    const path = m[3] ? 'Self::' : (m[1] ?? '');
    const name = m[3] ?? m[2];
    const named = index.byName.get(name);
    if (!named) continue;
    if (path === 'self.' || path === 'this.' || path === 'Self::') {
      out.push(...named.filter((f) => f.owner === from.owner));
    } else if (path.includes('.')) {
    } else {
      const before = text.slice(Math.max(0, m.index - 80), m.index);
      // A method on a struct literal: `Entry { .. }.dialog(`.
      if (/\}\s*\.$/.test(before)) {
        out.push(...named.filter((f) => f.owner !== undefined));
        continue;
      }
      const last = path.split('::').filter(Boolean).at(-1);
      if (last && /^[A-Z]/.test(last)) out.push(...named.filter((f) => f.owner === last));
      else {
        const free = named.filter((f) => f.owner === undefined);
        const module = new RegExp(`/${last}(?:/mod)?\\.rs$`);
        const near = free.filter((f) => (last ? module.test(f.file.path) : f.file === from.file));
        out.push(...(near.length > 0 ? near : free));
      }
    }
  }
  return out;
}

/** The `render` of each entity field `from` draws. */
function drawnEntities(index: CrateIndex, from: Fn): Fn[] {
  return [...body(from).matchAll(/\b(?:self|this)\.(\w+)\.clone\(\)/g)].flatMap((m) => {
    const type = index.entities.get(`${from.owner}.${m[1]}`);
    return type ? (index.byName.get('render') ?? []).filter((f) => f.owner === type) : [];
  });
}

const DEPTH = 4;

/** `root` and what it calls or draws inside the crate. */
function reach(index: CrateIndex, root: Fn, depth = DEPTH): Fn[] {
  const seen = new Set<Fn>([root]);
  let wave = [root];
  for (let d = 0; d < depth; d++) {
    wave = wave
      .flatMap((f) => [...callees(index, f), ...drawnEntities(index, f)])
      .filter((f) => !seen.has(f));
    for (const f of wave) seen.add(f);
  }
  return [...seen];
}

/** A helper that returns the dialog is judged at its callers, with what they put round it. */
function judged(index: CrateIndex, at: Fn, returns: RegExp, seen = new Set<Fn>()): Fn[] {
  if (!returns.test(signature(at))) return [at];
  seen.add(at);
  const callers = index.fns.filter((f) => !seen.has(f) && callees(index, f).includes(at));
  if (callers.length === 0) return [at];
  return callers.flatMap((f) => judged(index, f, returns, seen));
}

const DIALOG_RETURN = /->[^{]*\bDialog\b/;
const CONTROL =
  /(?<![\w.]|fn )(?:field|form_input|form_textarea|form_select|form_checkbox|form_radio_group|form_switch|secret_input|number_stepper|tags_input)\(/;
const STATES_DRAFT = /\.draft\((?!\))/;
const HINT_DRAFT = 'draft(Draft::..): what a dismissal does with the typed text';
const SUBMITS = /(?<![\w.]|fn )(?:submits|chorded)\(/;

/** Calls of the shared `name` in the crate, a same-named local function not counted. */
function sharedCalls(index: CrateIndex, name: string): { file: SourceFile; at: number }[] {
  const call = new RegExp(`(?<![\\w.]|fn |::)${name}\\(`, 'g');
  return index.crate.files.flatMap((file) => {
    const root = fileImports(file.code).get(name);
    const own = (index.byName.get(name) ?? []).some(
      (f) => f.owner === undefined && f.file === file,
    );
    if (own || (root !== undefined && !/^(?:kira_|crate$|super$)/.test(root))) return [];
    return [...file.code.matchAll(call)].map((m) => ({ file, at: m.index }));
  });
}

/** `config_pane::frame` is `framed` for a config file dialog of another crate. */
function paneFrames(index: CrateIndex): { file: SourceFile; at: number }[] {
  return index.crate.files.flatMap((file) =>
    [...file.code.matchAll(/(?<![\w.])config_pane::frame\(/g)].map((m) => ({ file, at: m.index })),
  );
}

/** The functions that show a dialog or popover opened by `opener`. */
function overlayRoots(index: CrateIndex, opener: string): Fn[] {
  const calls = sharedCalls(index, opener);
  if (opener === 'framed') calls.push(...paneFrames(index));
  const roots = calls.flatMap(({ file, at }) => {
    const f = enclosing(index, file, at);
    return f ? judged(index, f, DIALOG_RETURN) : [];
  });
  return [...new Set(roots)];
}

interface Hit {
  kind: BlockKind;
  file: SourceFile;
  at: number;
  hint: string;
}

const matches = (f: Fn, re: RegExp): { file: SourceFile; at: number }[] =>
  [...body(f).matchAll(new RegExp(re.source, 'g'))].map((m) => ({
    file: f.file,
    at: f.open + m.index,
  }));

const HINT_SUBMIT = 'submits(..) from kira-core, on the dialog';
const HINT_FOOTER = 'SubmitFooter, submit_footer_without_chip or SaveFooter';
const HINT_POPOVER = 'popover_footer from kira-core';
const DIALOG_VARIANT = /\bButtonVariant::Dialog(?:Primary|Danger)\b/;
// A Cancel drawn in a popover form means its footer is hand-built.
const POPOVER_CANCEL = /\bACTION_CANCEL_LABEL\b/;
const PRIMARY_BUTTON = /(?<![\w.]|fn )primary_button\(/;
const FOOTER_OWNER = /\/kira-core\/src\/view\/dialog_host\.rs$/;

/** `form-submit` and `hand-submit`. */
function formHits(index: CrateIndex): Hit[] {
  const out: Hit[] = [];
  const byHand = (roots: readonly Fn[][], re: RegExp, hint = HINT_FOOTER) => {
    for (const reached of roots)
      for (const f of reached)
        if (!FOOTER_OWNER.test(f.file.path))
          for (const m of matches(f, re)) out.push({ kind: 'hand-submit', ...m, hint });
  };
  const dialogs = overlayRoots(index, 'framed').map((root) => ({ root, in: reach(index, root) }));
  const has = (reached: readonly Fn[], re: RegExp) => reached.some((f) => re.test(body(f)));
  for (const d of dialogs) {
    if (!has(d.in, CONTROL) || has(d.in, SUBMITS)) continue;
    out.push({ kind: 'form-submit', file: d.root.file, at: d.root.start, hint: HINT_SUBMIT });
  }
  const popoverRoots = overlayRoots(index, 'point_popover').map((root) => ({
    root,
    in: reach(index, root),
  }));
  for (const p of popoverRoots) {
    // Read in the root alone: a call on what it reaches is another popover's.
    if (!has(p.in, CONTROL) || STATES_DRAFT.test(body(p.root))) continue;
    out.push({ kind: 'draft-popover', file: p.root.file, at: p.root.start, hint: HINT_DRAFT });
  }
  const popovers = popoverRoots.map((p) => p.in);
  byHand(
    [...dialogs.map((d) => d.in), ...popovers].filter(
      (r) => index.crate.name === 'kira-core' || has(r, CONTROL),
    ),
    DIALOG_VARIANT,
  );
  byHand(
    popovers.filter((r) => has(r, CONTROL)),
    POPOVER_CANCEL,
    HINT_POPOVER,
  );
  byHand(
    dialogs.map((d) => d.in).filter((r) => has(r, /(?<![\w.]|fn )submits\(/)),
    PRIMARY_BUTTON,
  );
  return out;
}

/** A control builder; `search_field`, pickers and `date_field` need no label. */
const BARE =
  /(?<![\w.]|fn )(?:form_input|form_textarea|form_select|form_radio_group|secret_input|number_stepper|tags_input)\(/g;
const FIELD_CALL = /(?<![\w.]|fn )field\(/;

/** The arguments of every call of `name` in `code`, as `[from, to)`. */
function argumentsOf(code: string, name: RegExp): [number, number][] {
  return [...code.matchAll(new RegExp(name.source, 'g'))].map((m) => {
    const open = code.indexOf('(', m.index);
    return [open, closing(code, open)];
  });
}

/** Each call `name` matches, arguments and the chain on it. */
function spansOf(code: string, name: RegExp): [number, number][] {
  return [...code.matchAll(new RegExp(name.source, 'g'))].map((m) => {
    const open = code.indexOf('(', m.index);
    let end = closing(code, open);
    for (const link of chain(code, end)) end = link.args[1] + 1;
    return [open, end];
  });
}

const within = (spans: readonly [number, number][], at: number) =>
  spans.some(([from, to]) => from < at && at < to);

/** Where the statement holding `at` begins, inside the block of `from`. */
function statementStart(code: string, from: number, at: number): number {
  let start = from + 1;
  for (let i = from + 1; i < at; i++) {
    const c = code[i];
    if (c === '(' || c === '[') {
      const end = closing(code, i);
      if (end <= at) i = end - 1;
    } else if (c === '{') {
      const end = closing(code, i);
      if (end <= at) i = end - 1;
      else start = i + 1;
    } else if (c === ';') start = i + 1;
    else if (c === '}') start = i + 1;
  }
  return start;
}

/** Whether the value of the `let name` at `from` ends up in `field(..)` later in the function. */
function letReachesField(code: string, f: Fn, name: string, from: number, field: RegExp): boolean {
  const rest = code.slice(from, f.end);
  const uses = new RegExp(`(?<![\\w.])${name}(?![\\w(])`, 'g');
  const spans = spansOf(rest, field);
  return [...rest.matchAll(uses)].some((m) => within(spans, m.index));
}

/** Whether the helper that takes the control puts it in `field`. */
function wrappedByHelper(index: CrateIndex, f: Fn, at: number): boolean {
  const code = f.file.code;
  const calls = [...code.slice(f.open, at).matchAll(/(?<![\w])(\w+)\(/g)];
  return calls.some((m) => {
    const open = f.open + m.index + m[0].length - 1;
    if (closing(code, open) <= at) return false;
    return (index.byName.get(m[1]) ?? []).some((h) => FIELD_CALL.test(body(h)));
  });
}

function bareControls(index: CrateIndex): Hit[] {
  const roots = [...overlayRoots(index, 'framed'), ...overlayRoots(index, 'point_popover')];
  const inFile = roots.flatMap((root) =>
    reach(index, root).filter((f) => f.file === root.file || f === root),
  );
  return [...new Set(inFile)].flatMap((f) => {
    const code = f.file.code;
    // A closure over `field` wraps like `field` itself.
    const closures = [...body(f).matchAll(/\blet\s+(\w+)\s*=\s*\|[^|]*\|/g)].filter((m) => {
      const from = f.open + m.index;
      return FIELD_CALL.test(code.slice(from, statementEnd(code, from)));
    });
    const wrappers = new RegExp(
      [FIELD_CALL.source, ...closures.map((m) => `(?<![\\w.])${m[1]}\\(`)].join('|'),
    );
    const spans = spansOf(body(f), wrappers);
    // A box handed to another control is that control's.
    const inner = argumentsOf(body(f), BARE);
    return [...body(f).matchAll(BARE)].flatMap((m) => {
      const at = f.open + m.index;
      if (within(spans, m.index) || within(inner, m.index) || wrappedByHelper(index, f, at))
        return [];
      // A child added later to a `field` held in a `let`.
      const receiver = /(?<![\w.])(\w+)\s*\.child\(\s*$/.exec(code.slice(f.open, at))?.[1];
      if (
        receiver &&
        new RegExp(`\\blet\\s+(?:mut\\s+)?${receiver}\\s*=\\s*field\\(`).test(body(f))
      )
        return [];
      const start = statementStart(code, f.open, at);
      const bound = /^\s*let\s+(?:mut\s+)?(\w+)/.exec(code.slice(start, at))?.[1];
      if (bound && letReachesField(code, f, bound, statementEnd(code, start), wrappers)) return [];
      // Returned as the function's value: the caller is read instead.
      if (bound === undefined && !/\.(?:child|body)\(\s*$/.test(code.slice(f.open, at))) return [];
      if (bound !== undefined) {
        const later = code.slice(statementEnd(code, start), f.end);
        if (!new RegExp(`\\.(?:child|body)\\(\\s*${bound}\\b`).test(later)) return [];
      }
      return [{ kind: 'bare-control' as const, file: f.file, at, hint: 'field(..), with a label' }];
    });
  });
}

const TEXT_HELPER =
  /^\s*(?:mark\(\s*"[^"]*"\s*,\s*)?(?:kira_ui::)?(?:controls::)?(?:text|data_text|muted\w*|subtle|hint|medium_of)\(/;
const LABELLED =
  /(?<![\w.]|fn )(?:form_input|form_textarea|form_select|form_radio_group|form_switch|form_checkbox|secret_input|number_stepper|tags_input)\(/;
const BARE_BOX = /(?<![\w.])(?:toolbar|panel)\(/;
/** A control, or a plain box holding one. A named helper brings its own label. */
const CONTROL_START = new RegExp(
  `^\\s*(?:\\w+::)*(?:(?:div|row|column|grow|h_flex|v_flex)\\(|${LABELLED.source.replace('(?<![\\w.]|fn )', '')})`,
);

/** `expression`, or the value of the `let` it names, read in `f` before `at`. */
function resolved(f: Fn, expression: string, at: number): string {
  if (!/^\w+$/.test(expression)) return expression;
  const code = f.file.code;
  const lets = new RegExp(`\\blet\\s+(?:mut\\s+)?${expression}\\b[^=;]*=(?!=)`, 'g');
  const last = [...code.slice(f.open, at).matchAll(lets)].at(-1);
  if (!last) return expression;
  const from = f.open + last.index + last[0].length;
  return code.slice(from, statementEnd(code, from)).trim();
}

function handLabels(index: CrateIndex): Hit[] {
  return index.fns.flatMap((f) => {
    const code = f.file.code;
    const out: Hit[] = [];
    for (const m of body(f).matchAll(/\.child\(/g)) {
      const open = f.open + m.index + m[0].length - 1;
      const end = closing(code, open);
      const first = code.slice(open + 1, end - 1);
      if (!TEXT_HELPER.test(first)) continue;
      const next = chain(code, end)[0];
      if (next?.name !== 'child') continue;
      const outer = resolved(f, code.slice(...next.args).trim(), open);
      if (!CONTROL_START.test(outer)) continue;
      const second = outer.replace(
        /\.child\(\s*(\w+)\s*\)/g,
        (_, name) => `.child(${resolved(f, name, open)})`,
      );
      if (!LABELLED.test(second) || FIELD_CALL.test(second)) continue;
      if (/^\s*(?:\w+::)*hint\(/.test(first) && /form_checkbox\(/.test(second)) continue;
      const start = statementStart(code, f.open, open);
      const head = code.slice(start, open);
      if (
        BARE_BOX.test(head) ||
        within(spansOf(code.slice(f.open, f.end), FIELD_CALL), open - f.open)
      )
        continue;
      out.push({ kind: 'hand-label', file: f.file, at: open, hint: 'field(label, control)' });
    }
    return out;
  });
}

/** Paths of `gpui_component` a screen may name. */
const LIBRARY_ALLOWED = [
  'init',
  'h_flex',
  'v_flex',
  'IndexPath',
  'ActiveTheme',
  'diff::DiffSide',
  'searchable_list::SearchableVec',
  'highlighter::after_tree_drops',
  'dialog::Confirm',
  ...[
    'InputState',
    'InputEvent',
    'TextareaState',
    'TextareaMode',
    'Enter',
    'Escape',
    'MoveUp',
    'MoveDown',
    'Copy',
    'Cut',
    'Paste',
    'Redo',
    'SelectAll',
    'Undo',
  ].map((n) => `input::${n}`),
  'select::SelectState',
  'select::SelectEvent',
  'select::SelectGroup',
  'date_picker::DatePickerState',
  'date_picker::DatePickerEvent',
];

const allowed = (path: string): boolean =>
  LIBRARY_ALLOWED.some((a) => path === a || path.startsWith(`${a}::`));

/** Each leaf path of one `use` tree, with where it starts. */
function leaves(tree: string, offset: number, prefix: string): { path: string; at: number }[] {
  const brace = tree.indexOf('{');
  if (brace < 0) {
    const path = prefix + tree.replace(/\s+as\s+\w+\s*$/, '').replace(/\s+/g, '');
    return path ? [{ path, at: offset + tree.length - tree.trimStart().length }] : [];
  }
  const head = prefix + tree.slice(0, brace).replace(/\s+/g, '');
  const out: { path: string; at: number }[] = [];
  const end = closing(tree, brace) - 1;
  let from = brace + 1;
  for (let i = from; i <= end; i++) {
    if (tree[i] === '{') i = closing(tree, i) - 1;
    else if (tree[i] === ',' || i === end) {
      const item = tree.slice(from, i);
      if (item.trim()) out.push(...leaves(item, offset + from, head));
      from = i + 1;
    }
  }
  return out;
}

function libraryHits(file: SourceFile): Hit[] {
  const { code } = file;
  const hint = 'the kira-ui control, or allow the type in gpuiBlocks.ts';
  const found: { path: string; at: number }[] = [];
  const uses: [number, number][] = [];
  for (const m of code.matchAll(/\buse\s+(?:::)?([^;]+);/g)) {
    uses.push([m.index, m.index + m[0].length]);
    found.push(...leaves(m[1], m.index + m[0].indexOf(m[1]), ''));
  }
  for (const m of code.matchAll(/\bgpui_component(?:::\w+)+/g))
    if (!within(uses, m.index)) found.push({ path: m[0], at: m.index });
  return found
    .filter((l) => l.path.startsWith('gpui_component::') && !allowed(l.path.slice(16)))
    .map((l) => ({ kind: 'library', file, at: l.at, hint }));
}

/** Calls of `names` that mean the `gpui` or library function, not a local of the same name. */
function libraryCalls(file: SourceFile, names: string): number[] {
  const imports = fileImports(file.code);
  const call = new RegExp(`(?<![\\w.]|fn )((?:\\w+::)*)(${names})\\(`, 'g');
  return [...file.code.matchAll(call)]
    .filter((m) => {
      const root = m[1] ? m[1].split('::')[0] : imports.get(m[2]);
      return root === 'gpui' || root === 'gpui_component';
    })
    .map((m) => m.index);
}

const STOPS_ONLY = /^\s*(?:move\s+)?\|[^|]*\|\s*\{?\s*cx\.stop_propagation\(\);?\s*\}?\s*,?\s*$/;

/** A widget crate's bases call `pressable`; only a press wired on an element counts there. */
function pressHits(file: SourceFile, bases = false): Hit[] {
  const { code } = file;
  const hint = 'list_row, virtual_list or a kira-ui control';
  const at: number[] = [];
  for (const m of code.matchAll(
    /\.on_click\(|\.on_mouse_down\(\s*(?:\w+::)*MouseButton::Left\b/g,
  )) {
    const open = code.indexOf('(', m.index);
    let args = code.slice(open + 1, closing(code, open) - 1);
    if (m[0].startsWith('.on_mouse_down')) args = args.slice(args.indexOf(',') + 1);
    if (!STOPS_ONLY.test(args)) at.push(m.index);
  }
  if (!bases) for (const m of code.matchAll(/(?<![\w.]|fn )pressable\(/g)) at.push(m.index);
  return at.map((i) => ({ kind: 'hand-press', file, at: i, hint }));
}

const STATE_STYLE =
  /\.(?:hover|focus|focus_visible|active)\(\s*(?:move\s+)?\||\.group_hover\(\s*(?:[^,()|]|\([^()]*\))+,\s*(?:move\s+)?\|/g;
const POINTER = /\.cursor_pointer\(\)/g;
// `Role::X, label` is a mark's record for specs, not a role of the element.
const ROLE = /\bRole::(?:Button|Tab|Link|RadioButton|CheckBox|ListBoxOption)\b(?!\s*,)/g;

/** `hand-state`, `hand-cursor` and `hand-role`. */
function faceHits(crate: Crate, file: SourceFile): Hit[] {
  if (PRESS_BASE.test(file.path)) return [];
  const found = (kind: BlockKind, re: RegExp, hint: string): Hit[] =>
    [...file.code.matchAll(re)].map((m) => ({ kind, file, at: m.index, hint }));
  return [
    ...(GRIP_BASE.test(file.path)
      ? []
      : found('hand-state', STATE_STYLE, 'face(..) from kira-ui, or HoverActions')),
    ...found('hand-cursor', POINTER, 'face(..): only a link takes the hand'),
    // `kira-ui`'s bases state their own roles.
    ...(crate.name === 'kira-ui'
      ? []
      : found('hand-role', ROLE, 'face(..) or a kira-ui control, which states it')),
  ];
}

/** A layer placed, ordered or dismissed by hand. */
function layeringHits(file: SourceFile): number[] {
  const { code } = file;
  const own =
    /\.(?:on_mouse_down_out|hoverable_tooltip)\(|\bZ_[A-Z]+\b|(?<![\w.]|fn )over_window\(/g;
  return [
    ...[...code.matchAll(own)].map((m) => m.index),
    ...libraryCalls(file, 'deferred|anchored'),
  ];
}

function overlayHits(file: SourceFile): Hit[] {
  const { code } = file;
  const surfaces = /\.(?:floating_surface|dialog_surface)\(|(?<![\w.]|fn )scrim\(/g;
  const at = [...[...code.matchAll(surfaces)].map((m) => m.index), ...layeringHits(file)];
  return at.map((i) => ({
    kind: 'hand-overlay',
    file,
    at: i,
    hint: 'point_popover, the overlay widgets or framed',
  }));
}

/** `hand-overlay` and `library` for a widget crate. */
function widgetHits(crate: Crate): Hit[] {
  return crate.files.flatMap((file) => {
    if (FLOAT_BASE.test(file.path)) return [];
    const pressing = PRESSING_CRATES.has(crate.name)
      ? [...(PRESS_BASE.test(file.path) ? [] : pressHits(file, true)), ...faceHits(crate, file)]
      : [];
    const layering = layeringHits(file).map(
      (at): Hit => ({ kind: 'hand-overlay', file, at, hint: 'float, the base of every layer' }),
    );
    if (crate.name !== 'kira-ui') return [...layering, ...pressing];
    const popups = /\bgpui_component::(?:\{[^}]*?)?\b(?:popover|hover_card|PopupMenu)\b/g;
    const library = [...file.code.matchAll(popups)].map(
      (m): Hit => ({
        kind: 'library',
        file,
        at: m.index,
        hint: 'point_popover, menu, delayed_card',
      }),
    );
    return [...layering, ...library, ...pressing];
  });
}

const ERROR_WORDS = [
  /\.text_color\(\s*(?:\w+::)*colours::ERROR\w*/g,
  /(?<![\w.]|fn )(?:toned|note|remark|toned_of|note_of)\(\s*(?:\w+::)*Tone::Error\b/g,
  /(?<![\w.]|fn )inked\w*\(\s*(?:\w+::)*colours::ERROR\w*/g,
];

function wordHits(file: SourceFile): Hit[] {
  const { code } = file;
  const out: Hit[] = [];
  const add = (kind: BlockKind, at: number, hint: string) => out.push({ kind, file, at, hint });
  for (const re of ERROR_WORDS)
    for (const m of code.matchAll(re))
      add('error-words', m.index, 'error_alert, field_error or failure_words');
  for (const m of code.matchAll(/(?<![\w.]|fn )failure_words(?:_of)?\(/g))
    add('failure-words', m.index, 'error_alert unless the web draws red words');
  const quiet = /(?<![\w.]|fn )(?:text|muted\w*|subtle|hint|note|toned|data_text)\(/g;
  const owned = spansOf(code, /(?<![\w.]|fn )(?:inline_state|query_state|spinner_line)\(/);
  for (const [open, end] of argumentsOf(code, quiet))
    if (/\b[A-Z0-9_]+_LOADING\b/.test(code.slice(open, end)) && !within(owned, open))
      add('loading-words', open, 'inline_state, query_state or spinner_line');
  return out;
}

function listHits(file: SourceFile): Hit[] {
  const out: Hit[] = libraryCalls(file, 'uniform_list|list|v_virtual_list').map((at) => ({
    kind: 'raw-list',
    file,
    at,
    hint: 'virtual_list from kira-ui',
  }));
  const names = /^"(?:up|down|home|end|pageup|pagedown)"/;
  const source = file.lines.join('\n');
  for (const m of file.code.matchAll(/\bconst\s+\w+\s*:\s*&(?:'static\s+)?str\s*=\s*(?=")/g))
    if (names.test(source.slice(m.index + m[0].length)))
      out.push({ kind: 'key-const', file, at: m.index, hint: 'virtual_list, list::roving' });
  return out;
}

export function blockSites(
  crates: readonly Crate[],
  except: ReturnType<typeof exceptions>,
): Site[] {
  const judged = (c: Crate) => inBlockScope(c) || WIDGET_CRATES.has(c.name);
  return crates.filter(judged).flatMap((crate) => {
    const index = indexCrate(crate);
    const screen = () => [
      ...crate.files.flatMap((file) => [
        ...libraryHits(file),
        ...pressHits(file),
        ...faceHits(crate, file),
        ...overlayHits(file),
        ...wordHits(file),
        ...listHits(file),
      ]),
      ...formHits(index),
      ...handLabels(index),
      ...bareControls(index),
    ];
    const hits = inBlockScope(crate) ? screen() : widgetHits(crate);
    const seen = new Set<string>();
    return hits.flatMap(({ kind, file, at, hint }) => {
      const id = `${kind} ${file.path}:${at}`;
      if (seen.has(id)) return [];
      seen.add(id);
      const fn = enclosing(index, file, at)?.name ?? 'use';
      if (except.excepted(kind, file.path, fn)) return [];
      const line = lineAt(file.code, at);
      const text = file.lines[line - 1].trim();
      return [{ kind, crate: crate.name, file: file.path, line, text, hint }];
    });
  });
}
