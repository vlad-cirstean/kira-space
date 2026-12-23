#!/usr/bin/env bun
/**
 * Rewrites Playwright-only reads into the driver-neutral surface. Edits by source range, so a line
 * with no edit stays byte equal; a shape it does not know stays and shows up as residue.
 *
 * bun scripts/spec-conversion/codemod.ts [--dry] (--all | <file>...)
 */
import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { PARTS } from '../../packages/workbench/src/testing/ui/driver/parts';
import { dotted, lineOf, type Node, parseTs, walk } from '../checks/astWalk';
import { selectorArg, specNeutralHits } from '../checks/specNeutral';
import { ROOT } from '../dedup/config';

const API = '@workbench/testing/ui/driver/api';
const EXPECT = '@workbench/testing/ui/driver/expect';
const FIXTURES = /^(\.{1,2}\/(.*\/)?|@workbench\/testing\/ui\/)fixtures$/;
const WEB = '@workbench/testing/ui/driver/web';
const PARTS_MODULE = '@workbench/testing/ui/driver/parts';
const DRIVER_MODULES: ReadonlySet<string> = new Set([API, EXPECT, WEB, PARTS_MODULE]);
// The app's `tests/ui/fixtures.ts`, which re-exports the driver modules' spec surface.
const APP_FIXTURES = /^(?:\.\/|(?:\.\.\/)+)fixtures$/;

const TYPE_NAMES: Readonly<Record<string, string>> = {
  Page: 'UiPage',
  Locator: 'UiLocator',
  Mouse: 'UiMouse',
  Keyboard: 'UiKeyboard',
  Clock: 'UiClock',
  ConsoleMessage: 'UiConsoleMessage',
};

interface Edit {
  start: number;
  end: number;
  text: string;
}

/** Applies the outermost of overlapping edits; a later pass picks up the rest. */
function apply(source: string, edits: Edit[]): string {
  edits.sort((a, b) => a.start - b.start || b.end - a.end);
  let out = '';
  let at = 0;
  for (const e of edits) {
    if (e.start < at) continue;
    out += source.slice(at, e.start) + e.text;
    at = e.end;
  }
  return out + source.slice(at);
}

type Pass = (source: string, ast: Node, use: Uses) => Edit[];

/** Driver names a file needs, each under a local name that shadows nothing. */
class Uses {
  private readonly taken = new Set<string>();
  readonly needed = new Map<string, { module: string; name: string; type: boolean }>();

  constructor(ast: Node) {
    walk(ast, (node) => {
      const ids: (Node | undefined)[] = [];
      if (node.type === 'VariableDeclarator') ids.push(node.id);
      if (node.type === 'FunctionDeclaration') ids.push(node.id);
      if (/Function/.test(node.type)) ids.push(...(node.params ?? []));
      for (const id of ids) {
        if (!id) continue;
        walk(id, (n) => {
          if (n.type === 'Identifier') this.taken.add(n.name);
        });
      }
    });
  }

  local(module: string, name: string, type = false): string {
    const alias = this.taken.has(name) ? `ui${name[0]?.toUpperCase()}${name.slice(1)}` : name;
    this.needed.set(alias, { module, name, type });
    return alias;
  }
}

const importTypes: Pass = (_source, ast, use) => {
  const edits: Edit[] = [];
  const renamed = new Map<string, string>();
  for (const node of ast.body as Node[]) {
    if (node.type !== 'ImportDeclaration') continue;
    const from: string = node.source.value;
    const playwright = from === '@playwright/test';
    // The workbench fixtures re-export `expect` alone; the app's re-export the whole surface.
    if (!playwright && (APP_FIXTURES.test(from) || !FIXTURES.test(from))) continue;
    const kept: Node[] = [];
    for (const spec of node.specifiers as Node[]) {
      const imported: string = spec.imported?.name ?? '';
      const local: string = spec.local.name;
      const neutral = playwright ? TYPE_NAMES[imported] : undefined;
      if (neutral) {
        use.local(API, neutral, true);
        renamed.set(local, neutral);
      } else if (imported === 'expect' && local === 'expect') {
        use.needed.set('expect', { module: EXPECT, name: 'expect', type: false });
      } else kept.push(spec);
    }
    if (kept.length === node.specifiers.length) continue;
    const names = kept.map((s) => {
      const prefix = s.importKind === 'type' && node.importKind !== 'type' ? 'type ' : '';
      const from = s.imported?.name;
      return `${prefix}${from && from !== s.local.name ? `${from} as ` : ''}${s.local.name}`;
    });
    const kind = node.importKind === 'type' ? 'type ' : '';
    edits.push({
      start: node.start,
      end: node.end,
      text: names.length ? `import ${kind}{ ${names.join(', ')} } from '${from}';` : '',
    });
  }
  walk(ast, (node) => {
    if (node.type === 'TSTypeReference' && node.typeName.type === 'Identifier') {
      const to = renamed.get(node.typeName.name);
      if (to) edits.push({ start: node.typeName.start, end: node.typeName.end, text: to });
    }
    if (node.type === 'TSImportType' && node.source?.value === '@playwright/test') {
      const to = TYPE_NAMES[node.qualifier?.name ?? ''];
      if (!to) return;
      edits.push({ start: node.source.start, end: node.source.end, text: `'${API}'` });
      edits.push({ start: node.qualifier.start, end: node.qualifier.end, text: to });
    }
  });
  return edits;
};

const waits: Pass = (source, ast, use) => {
  const edits: Edit[] = [];
  walk(ast, (node) => {
    if (node.type !== 'CallExpression' || node.callee.property?.name !== 'waitForTimeout') return;
    const page = source.slice(node.callee.object.start, node.callee.object.end);
    const ms = source.slice(node.arguments[0].start, node.arguments[0].end);
    edits.push({
      start: node.start,
      end: node.end,
      text: `${use.local(WEB, 'settle')}(${page}, 'REASON?', ${ms})`,
    });
  });
  return edits;
};

// Longest first, so no class is replaced inside a longer one.
const WEB_PARTS = Object.entries(PARTS)
  .filter(([, p]) => /^\.[\w-]+$/.test(p.web))
  .sort((a, b) => b[1].web.length - a[1].web.length);

function partPattern(web: string): RegExp {
  return new RegExp(`(?<![\\w\\\\-])${web.replace('.', '\\.')}(?![\\w-])`, 'g');
}

function withParts(text: string, part: () => string): string {
  let out = text;
  for (const [name, p] of WEB_PARTS) {
    out = out.replace(partPattern(p.web), () => `\${${part()}('${name}')}`);
  }
  return out;
}

const parts: Pass = (source, ast, use) => {
  const edits: Edit[] = [];
  const part = (): string => use.local(PARTS_MODULE, 'part');
  walk(ast, (node) => {
    if (node.type !== 'CallExpression') return;
    const arg = selectorArg(node);
    if (arg?.type === 'StringLiteral') {
      const whole = WEB_PARTS.find(([, p]) => p.web === arg.value);
      if (whole) {
        edits.push({ start: arg.start, end: arg.end, text: `${part()}('${whole[0]}')` });
        return;
      }
      const escaped = arg.value.replace(/[`\\]/g, '\\$&').replace(/\$\{/g, '\\${');
      const next = withParts(escaped, part);
      if (next !== escaped) edits.push({ start: arg.start, end: arg.end, text: `\`${next}\`` });
    } else if (arg?.type === 'TemplateLiteral') {
      for (const quasi of arg.quasis as Node[]) {
        const raw = source.slice(quasi.start, quasi.end);
        const next = withParts(raw, part);
        if (next !== raw) edits.push({ start: quasi.start, end: quasi.end, text: next });
      }
    }
  });
  return edits;
};

const unwrap = (node: Node): Node =>
  /^(?:TSAsExpression|TSNonNullExpression|TSTypeAssertion)$/.test(node.type)
    ? unwrap(node.expression)
    : node;

/** `receiver.evaluate(fn, arg?)` with an inline function; `body` is its one expression. */
function evaluation(node: Node) {
  if (node.type !== 'CallExpression' || node.callee.type !== 'MemberExpression') return;
  if (node.callee.property.name !== 'evaluate') return;
  const fn: Node | undefined = node.arguments[0];
  if (fn?.type !== 'ArrowFunctionExpression' && fn?.type !== 'FunctionExpression') return;
  let body: Node = fn.body;
  if (body.type === 'BlockStatement') {
    const only = body.body.length === 1 ? body.body[0] : undefined;
    if (only?.type === 'ReturnStatement' && only.argument) body = only.argument;
    else if (only?.type === 'ExpressionStatement') body = only.expression;
    else return;
  }
  const param = fn.params.length === 1 && fn.params[0].type === 'Identifier';
  return {
    receiver: node.callee.object as Node,
    body: unwrap(body),
    param: param ? (fn.params[0].name as string) : undefined,
    params: fn.params.length as number,
    args: node.arguments.slice(1) as Node[],
  };
}

const isParam = (node: Node | undefined, name: string | undefined): boolean =>
  !!node && !!name && unwrap(node).type === 'Identifier' && unwrap(node).name === name;

/** `el.name`, else undefined. */
const member = (node: Node, param: string | undefined): string | undefined =>
  node.type === 'MemberExpression' && !node.computed && isParam(node.object, param)
    ? node.property.name
    : undefined;

/** The CSS property a `getComputedStyle(el)...` expression reads. */
function styleProperty(node: Node, param: string | undefined): string | undefined {
  const styleOf = (n: Node): boolean =>
    n.type === 'CallExpression' &&
    dotted(n.callee).replace(/^window\./, '') === 'getComputedStyle' &&
    n.arguments.length === 1 &&
    isParam(n.arguments[0], param);
  if (node.type === 'CallExpression' && node.callee.property?.name === 'getPropertyValue') {
    const arg = node.arguments[0];
    return styleOf(node.callee.object) && arg?.type === 'StringLiteral' ? arg.value : undefined;
  }
  if (node.type !== 'MemberExpression' || node.computed || !styleOf(node.object)) return undefined;
  const kebab = (node.property.name as string).replace(/[A-Z]/g, (c) => `-${c.toLowerCase()}`);
  return kebab.replace(/^webkit-/, '-webkit-');
}

const SCROLL_KEY: Readonly<Record<string, string>> = {
  scrollLeft: 'left',
  scrollTop: 'top',
  scrollWidth: 'width',
  scrollHeight: 'height',
  clientWidth: 'clientWidth',
  clientHeight: 'clientHeight',
};

const RECT: Readonly<Record<string, string>> = {
  x: 'b?.x ?? Number.NaN',
  left: 'b?.x ?? Number.NaN',
  y: 'b?.y ?? Number.NaN',
  top: 'b?.y ?? Number.NaN',
  width: 'b?.width ?? Number.NaN',
  height: 'b?.height ?? Number.NaN',
  right: 'b ? b.x + b.width : Number.NaN',
  bottom: 'b ? b.y + b.height : Number.NaN',
};

function elementRead(
  e: NonNullable<ReturnType<typeof evaluation>>,
  on: string,
  use: Uses,
): string | undefined {
  const { body, param } = e;
  const parsed = /^(?:Number\.)?parseFloat$/.test(dotted(body.callee ?? body));
  if (body.type === 'CallExpression' && parsed && body.arguments.length === 1) {
    const property = styleProperty(body.arguments[0], param);
    return property
      ? `${use.local(WEB, 'style')}(${on}, '${property}').then(Number.parseFloat)`
      : undefined;
  }
  const property = styleProperty(body, param);
  if (property) return `${use.local(WEB, 'style')}(${on}, '${property}')`;

  const name = member(body, param);
  if (name && SCROLL_KEY[name]) {
    return `${use.local(WEB, 'scroll')}(${on}).read().then((s) => s.${SCROLL_KEY[name]})`;
  }
  if (name === 'textContent') return `${on}.textContent()`;
  if (name === 'value') return `${on}.inputValue()`;

  if (body.type === 'CallExpression' && member(body.callee, param) === 'getAttribute') {
    const arg = body.arguments[0];
    return arg?.type === 'StringLiteral' ? `${on}.getAttribute('${arg.value}')` : undefined;
  }
  // `el.getBoundingClientRect().height`
  const rect = body.type === 'MemberExpression' ? body.object : undefined;
  if (
    rect?.type === 'CallExpression' &&
    member(rect.callee, param) === 'getBoundingClientRect' &&
    RECT[body.property.name]
  ) {
    return `${on}.boundingBox().then((b) => ${RECT[body.property.name]})`;
  }
  // `el.scrollTop = 500`, a literal only: anything else needs a read first.
  if (body.type === 'AssignmentExpression' && body.operator === '=') {
    const to = member(body.left, param);
    if ((to === 'scrollTop' || to === 'scrollLeft') && body.right.type === 'NumericLiteral') {
      return `${use.local(WEB, 'scroll')}(${on}).to({ ${SCROLL_KEY[to]}: ${body.right.value} })`;
    }
  }
  return undefined;
}

// Callee names this pass recognises in spec source.
const PAGE_PASTEBOARD = {
  read: 'navigator.clipboard.readText',
  write: 'navigator.clipboard.writeText',
};

function navigatorCall(
  e: NonNullable<ReturnType<typeof evaluation>>,
  on: string,
  source: string,
  use: Uses,
): string | undefined {
  if (e.body.type !== 'CallExpression') return undefined;
  const callee = dotted(e.body.callee);
  if (callee === PAGE_PASTEBOARD.read && e.params === 0 && e.args.length === 0) {
    return `${use.local(WEB, 'clipboard')}.read(${on})`;
  }
  if (callee !== PAGE_PASTEBOARD.write) return undefined;
  const [value] = e.body.arguments as Node[];
  if (!value) return undefined;
  let written: Node | undefined;
  if (value.type === 'StringLiteral' && e.params === 0) written = value;
  else if (isParam(value, e.param) && e.args.length === 1) written = e.args[0];
  return written
    ? `${use.local(WEB, 'clipboard')}.write(${on}, ${source.slice(written.start, written.end)})`
    : undefined;
}

const reads: Pass = (source, ast, use) => {
  const edits: Edit[] = [];
  walk(ast, (node) => {
    const e = evaluation(node);
    if (!e) return;
    const on = source.slice(e.receiver.start, e.receiver.end);
    let text = navigatorCall(e, on, source, use);
    if (!text && e.param && e.args.length === 0) text = elementRead(e, on, use);
    if (text) edits.push({ start: node.start, end: node.end, text });
  });
  return edits;
};

/** `el === document.activeElement` of an `evaluate` call: the receiver that should be focused. */
function focusProbe(node: Node | undefined): Node | undefined {
  const e = node && evaluation(node);
  if (e?.body.type !== 'BinaryExpression' || e.body.operator !== '===') return undefined;
  const sides = [e.body.left as Node, e.body.right as Node];
  const active = sides.some((s) => dotted(s) === 'document.activeElement');
  return active && sides.some((s) => isParam(s, e.param)) ? e.receiver : undefined;
}

interface FocusClaim {
  soft: boolean;
  negated: boolean;
  receiver: Node;
  message: Node | undefined;
  timeout: Node | undefined;
}

/** `expect(await <probe>)` or `expect.poll(() => <probe>)`. */
function focusSubject(head: Node): Omit<FocusClaim, 'negated'> | undefined {
  const name = dotted(head.callee);
  const [actual, second] = head.arguments as (Node | undefined)[];
  if (name === 'expect' || name === 'expect.soft') {
    if (actual?.type !== 'AwaitExpression') return undefined;
    const receiver = focusProbe(actual.argument);
    return receiver
      ? { soft: name === 'expect.soft', receiver, message: second, timeout: undefined }
      : undefined;
  }
  if (name !== 'expect.poll' || actual?.type !== 'ArrowFunctionExpression') return undefined;
  const receiver = focusProbe(actual.body);
  if (!receiver || (second && second.type !== 'ObjectExpression')) return undefined;
  const out: Omit<FocusClaim, 'negated'> = {
    soft: false,
    receiver,
    message: undefined,
    timeout: undefined,
  };
  for (const p of (second?.properties ?? []) as Node[]) {
    if (p.key?.name === 'timeout') out.timeout = p.value;
    else if (p.key?.name === 'message') out.message = p.value;
    else return undefined;
  }
  return out;
}

/** `...toBe(true|false)` on a focus probe, `.not` included. */
function focusClaim(node: Node): FocusClaim | undefined {
  if (node.type !== 'CallExpression' || node.callee.property?.name !== 'toBe') return undefined;
  const flag = node.arguments[0];
  if (flag?.type !== 'BooleanLiteral') return undefined;
  let head: Node = node.callee.object;
  let negated = !flag.value;
  if (head.type === 'MemberExpression' && head.property.name === 'not') {
    head = head.object;
    negated = !negated;
  }
  const subject = head.type === 'CallExpression' ? focusSubject(head) : undefined;
  return subject ? { ...subject, negated } : undefined;
}

const focus: Pass = (source, ast, use) => {
  const edits: Edit[] = [];
  const slice = (n: Node): string => source.slice(n.start, n.end);
  walk(ast, (node, ancestors) => {
    const c = focusClaim(node);
    if (!c) return;
    use.needed.set('expect', { module: EXPECT, name: 'expect', type: false });
    const message = c.message ? `, ${slice(c.message)}` : '';
    const options = c.timeout ? `{ timeout: ${slice(c.timeout)} }` : '';
    const awaited = ancestors.at(-1)?.type === 'AwaitExpression' ? '' : 'await ';
    edits.push({
      start: node.start,
      end: node.end,
      text: `${awaited}expect${c.soft ? '.soft' : ''}(${slice(c.receiver)}${message})${
        c.negated ? '.not' : ''
      }.toBeFocused(${options})`,
    });
  });
  return edits;
};

/** Adds the imports the passes asked for, after the last import, skipping what is already there. */
function addImports(source: string, use: Uses): string {
  const ast = parseTs(source);
  const imports = (ast.body as Node[]).filter((n) => n.type === 'ImportDeclaration');
  const bound = new Set<string>();
  for (const decl of imports) {
    for (const s of decl.specifiers as Node[]) bound.add(s.local.name);
  }
  const byModule = new Map<string, { names: string[]; type: boolean }>();
  for (const [local, need] of use.needed) {
    if (bound.has(local)) continue;
    const entry = byModule.get(need.module) ?? { names: [], type: true };
    entry.names.push(local === need.name ? local : `${need.name} as ${local}`);
    entry.type &&= need.type;
    byModule.set(need.module, entry);
  }
  if (byModule.size === 0) return source;
  const lines = [...byModule].map(
    ([module, e]) =>
      `import ${e.type ? 'type ' : ''}{ ${e.names.sort().join(', ')} } from '${module}';`,
  );
  const last = imports.at(-1);
  if (!last) return `${lines.join('\n')}\n${source}`;
  return `${source.slice(0, last.end)}\n${lines.join('\n')}${source.slice(last.end)}`;
}

/** `name`, `name as local`, or with a `type` marker unless the whole import has one. */
function specifierText(spec: Node, declKind: string): string {
  const type = declKind !== 'type' && spec.importKind === 'type' ? 'type ' : '';
  const imported: string = spec.imported.name;
  const local: string = spec.local.name;
  return `${type}${imported === local ? local : `${imported} as ${local}`}`;
}

/** One import line per spec: the driver names move into its `fixtures` import. Separate lines per
 * driver module are the same block in every spec. */
function foldDriverImports(source: string): string {
  const imports = (parseTs(source).body as Node[]).filter((n) => n.type === 'ImportDeclaration');
  const target = imports.find((n) => APP_FIXTURES.test(n.source.value) && n.importKind !== 'type');
  const driver = imports.filter((n) => DRIVER_MODULES.has(n.source.value));
  if (!target || driver.length === 0) return source;
  const names = (target.specifiers as Node[]).map((s) => specifierText(s, 'value'));
  for (const decl of driver) {
    for (const spec of decl.specifiers as Node[]) {
      const own = specifierText(spec, decl.importKind);
      names.push(decl.importKind === 'type' ? `type ${own}` : own);
    }
  }
  const text = `import { ${[...new Set(names)].join(', ')} } from '${target.source.value}';`;
  const edits = [
    { start: target.start, end: target.end, text },
    ...driver.map((n) => ({
      start: n.start,
      // The line goes with its break.
      end: source[n.end] === '\n' ? n.end + 1 : n.end,
      text: '',
    })),
  ];
  return apply(source, edits);
}

const APP_MODULE =
  /^((?:\.\.\/)+)\.\.\/frontend\/src\/(?:state\/(?:settings|tab)Domain|studio\/views\/shared\/page\/display)$/;

/** App constants come through `tests/support`; `path` is relative to the file's own imports. */
const appImports: Pass = (_source, ast) =>
  (ast.body as Node[]).flatMap((node) => {
    if (node.type !== 'ImportDeclaration') return [];
    const up = APP_MODULE.exec(node.source.value)?.[1];
    if (!up) return [];
    const text = `'${up}support/appConstants'`;
    return [{ start: node.source.start, end: node.source.end, text }];
  });

export function convert(source: string): string {
  const use = new Uses(parseTs(source));
  let out = source;
  for (const pass of [appImports, importTypes, waits, parts, focus, reads]) {
    // Again while something nested was behind an outer edit.
    for (let round = 0; round < 4; round++) {
      const edits = pass(out, parseTs(out), use);
      if (edits.length === 0) break;
      out = apply(out, edits);
    }
  }
  if (out !== source) {
    // An emptied import line leaves no blank behind.
    out = addImports(out.replace(/^\n(?=import )/, ''), use).replace(
      /(import [^\n]*\n)\n(?=import )/g,
      '$1',
    );
  }
  return foldDriverImports(out);
}

const WEB_ONLY =
  /createElement\(|appendChild\(|insertAdjacentHTML|innerHTML\s*=|styleSheets|addStyleTag|DataTransfer|(?:Mutation|Resize|Intersection|Performance)Observer/;

/** Tests that look web-only by the plan's rule; each needs a fate. */
export function webOnlyTests(source: string): { line: number; title: string }[] {
  const out: { line: number; title: string }[] = [];
  walk(parseTs(source), (node) => {
    if (node.type !== 'CallExpression' || !/(?:^|[tT])est$/.test(dotted(node.callee))) return;
    const [title, ...rest] = node.arguments as Node[];
    const body = rest.at(-1);
    if (!title || !body || !WEB_ONLY.test(source.slice(body.start, body.end))) return;
    out.push({ line: lineOf(source, node.start), title: source.slice(title.start, title.end) });
  });
  return out;
}

function allSpecs(): string[] {
  const root = 'apps/kira-space/tests/ui';
  return readdirSync(join(ROOT, root), { recursive: true, encoding: 'utf8' })
    .filter((f) => f.endsWith('.spec.ts'))
    .map((f) => `${root}/${f}`)
    .sort();
}

function main(argv: string[]): number {
  const dry = argv.includes('--dry');
  const files = argv.includes('--all') ? allSpecs() : argv.filter((a) => !a.startsWith('--'));
  if (files.length === 0) {
    console.error('usage: codemod.ts [--dry] (--all | <file>...)');
    return 2;
  }
  let changed = 0;
  let residue = 0;
  for (const file of files) {
    const path = file.startsWith('/') ? file : join(ROOT, file);
    const source = readFileSync(path, 'utf8');
    const next = convert(source);
    if (next !== source) {
      changed++;
      if (!dry) writeFileSync(path, next);
    }
    for (const h of specNeutralHits(next)) {
      residue++;
      console.log(`residue ${file}:${h.line}: ${h.message}`);
    }
    for (const t of webOnlyTests(next)) console.log(`web-only ${file}:${t.line}: ${t.title}`);
  }
  console.log(`codemod: ${changed} of ${files.length} files changed, ${residue} residue`);
  return 0;
}

if (import.meta.main) process.exit(main(process.argv.slice(2)));
