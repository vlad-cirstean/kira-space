#!/usr/bin/env bun
/**
 * Shows that a conversion kept every claim. Per test and per helper it compares assertions
 * (matcher, negation, expected values, message, await, guards), waits, loop data and test
 * modifiers against `<base>`. `FAIL` lines are lost or changed claims; `note` lines are changes a
 * reviewer reads.
 *
 * bun scripts/spec-conversion/compare.ts <base> [file...]
 */
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { dotted, type Node, parseTs, walk } from '../checks/astWalk';
import { git, gitOk, ROOT } from '../dedup/config';

const SCOPE = ['apps/kira-space/tests/ui', 'packages/workbench/src/testing/ui'];

interface Claim {
  matcher: string;
  kind: string;
  negated: boolean;
  /** Canonical expected values and message. */
  args: string[];
  literals: string;
  message: string;
  options: string;
  awaited: boolean;
  /** Conditions, loops and catches between the claim and its test. */
  guards: number;
  subject: string;
  subjectSource: string;
  literalSubject: boolean;
  shown: string;
  /** Sources of the expected values, to tell a converted read from a changed value. */
  argSource: string;
}

interface Scope {
  claims: Claim[];
  controls: string[];
}

const IGNORED = new Set([
  'start',
  'end',
  'loc',
  'extra',
  'leadingComments',
  'trailingComments',
  'innerComments',
  'optional',
]);

/** A node as text, blind to layout and comments. */
function canon(node: Node | undefined): string {
  if (!node) return '';
  return JSON.stringify(node, (key, value) => (IGNORED.has(key) ? undefined : value));
}

/** Property names a converted read passes; no claim. */
function readNames(node: Node): Node[] {
  if (node.type !== 'CallExpression') return [];
  if (/^(?:style|uiStyle)$/.test(dotted(node.callee))) return node.arguments.slice(1);
  return node.callee.property?.name === 'getPropertyValue' ? node.arguments : [];
}

function literalsOf(nodes: Node[]): string {
  const found: string[] = [];
  const reads = new Set<Node>();
  for (const node of nodes) {
    walk(node, (n) => {
      for (const name of readNames(n)) reads.add(name);
      if (reads.has(n)) return;
      if (/^(?:String|Numeric|Boolean|BigInt)Literal$/.test(n.type)) found.push(String(n.value));
      if (n.type === 'NullLiteral') found.push('null');
      if (n.type === 'RegExpLiteral') found.push(`/${n.pattern}/${n.flags}`);
      if (n.type === 'TemplateElement') found.push(n.value.raw);
    });
  }
  return JSON.stringify(found.sort());
}

const EXPECT_HEAD = /^(?:expect|\w+Expect)(?:\.soft|\.poll)?$/;
const TEST_CALL = /^(?:\w*[tT]est|it)(?:\.(?:only|skip|fixme|slow|fail))?$/;
const DESCRIBE_CALL = /(?:^|\.)describe(?:\.(?:only|skip|fixme|serial|parallel))?$/;
const MODIFIER = /(?:\.(?:only|skip|fixme|slow|fail|setTimeout|configure|use)|^expect\.configure)$/;
const WAITER =
  /^(?:waitFor|waitForSelector|waitForURL|waitForEvent|waitForResponse|waitForRequest)$/;

const GUARD = new Set([
  'IfStatement',
  'ConditionalExpression',
  'LogicalExpression',
  'CatchClause',
  'SwitchCase',
  'ForStatement',
  'ForOfStatement',
  'ForInStatement',
  'WhileStatement',
  'DoWhileStatement',
]);

const isFunction = (n: Node): boolean => /(?:Function|FunctionExpression)/.test(n.type);

function testTitle(node: Node, source: string): string | undefined {
  if (node.type !== 'CallExpression') return undefined;
  const [title] = node.arguments as Node[];
  const body = node.arguments.at(-1);
  if (!TEST_CALL.test(dotted(node.callee)) || node.arguments.length < 2) return undefined;
  if (title?.type !== 'StringLiteral' && title?.type !== 'TemplateLiteral') return undefined;
  // `@web` in a title is the old spelling of the `tag` option; the test is the same one.
  return body && isFunction(body)
    ? source.slice(title.start, title.end).replace(/ @web(?=['"`]$)/, '')
    : undefined;
}

function describeTitle(node: Node, source: string): string | undefined {
  if (node.type !== 'CallExpression' || !DESCRIBE_CALL.test(dotted(node.callee))) return undefined;
  const [title] = node.arguments as Node[];
  if (title?.type !== 'StringLiteral' && title?.type !== 'TemplateLiteral') return undefined;
  return source.slice(title.start, title.end);
}

/** The innermost test, else the innermost named function, else the module. */
function scopeOf(
  ancestors: readonly Node[],
  names: Map<Node, string>,
): { name: string; depth: number } {
  for (let i = ancestors.length - 1; i >= 0; i--) {
    const node = ancestors[i] as Node;
    const name = names.get(node);
    if (name) return { name, depth: i };
    const fn = node.type === 'FunctionDeclaration' ? node.id?.name : undefined;
    const bound =
      node.type === 'VariableDeclarator' && node.init && isFunction(node.init)
        ? node.id?.name
        : undefined;
    if (fn || bound) return { name: `helper ${fn ?? bound}`, depth: i };
  }
  return { name: '<module>', depth: 0 };
}

interface Chain {
  head: Node;
  matcher: string;
  negated: boolean;
  via: string;
}

/** `expect(x).not.toBe(y)` seen from its matcher call. */
function chainOf(node: Node): Chain | undefined {
  if (node.type !== 'CallExpression' || node.callee.type !== 'MemberExpression') return undefined;
  const matcher: string = node.callee.property.name ?? '';
  let at: Node = node.callee.object;
  let negated = false;
  let via = '';
  while (at.type === 'MemberExpression') {
    const name = at.property.name;
    if (name === 'not') negated = !negated;
    else if (name === 'resolves' || name === 'rejects') via = `.${name}`;
    else return undefined;
    at = at.object;
  }
  if (at.type !== 'CallExpression') return undefined;
  const head = dotted(at.callee);
  return EXPECT_HEAD.test(head) ? { head: at, matcher, negated, via } : undefined;
}

interface Place {
  awaited: boolean;
  guards: number;
}

/** Whether the claim is awaited, and how many conditions or catches sit between it and its test. */
function placeOf(ancestors: readonly Node[], depth: number): Place {
  const inner = ancestors.slice(depth + 1);
  let parent = inner.at(-1);
  // `expect(..).toBe(..).catch(..)` swallows the failure.
  const handled =
    parent?.type === 'MemberExpression' && /^(?:catch|then|finally)$/.test(parent.property.name);
  if (handled) parent = inner.at(-3);
  const awaited =
    !handled &&
    /^(?:AwaitExpression|ReturnStatement|ArrowFunctionExpression)$/.test(parent?.type ?? '');
  const guards =
    inner.filter((n) => GUARD.has(n.type) || (n.type === 'TryStatement' && n.handler)).length +
    (handled ? 1 : 0);
  return { awaited, guards };
}

type Slice = (n: Node | undefined) => string;

/** The message and remaining poll options of `expect(..)`'s second argument. */
function second(head: string, node: Node | undefined): { message: string; options: string } {
  if (!head.endsWith('.poll') || node?.type !== 'ObjectExpression') {
    return { message: canon(node), options: '' };
  }
  let message = '';
  const rest: string[] = [];
  for (const p of node.properties as Node[]) {
    if (p.key?.name === 'message') message = canon(p.value);
    else if (p.key?.name !== 'timeout') rest.push(canon(p));
  }
  return { message, options: rest.join() };
}

function matcherClaim(node: Node, chain: Chain, place: Place, slice: Slice): Claim {
  const head = dotted(chain.head.callee);
  const [subject, extra] = chain.head.arguments as Node[];
  const args = node.arguments as Node[];
  const expected = args.filter((a) => !hasTimeout(a));
  const kind = head.endsWith('.poll') ? 'poll' : head.endsWith('.soft') ? 'soft' : 'expect';
  return {
    matcher: chain.matcher,
    kind: `${kind}${chain.via}`,
    negated: chain.negated,
    args: expected.map(canon),
    literals: literalsOf(expected),
    ...second(head, extra),
    ...place,
    subject: canon(subject),
    subjectSource: slice(subject),
    literalSubject: !!subject && /Literal$/.test(subject.type),
    shown: slice(node).replace(/\s+/g, ' ').slice(0, 160),
    argSource: args.map(slice).join(),
  };
}

function calledName(node: Node): string {
  if (node.type !== 'CallExpression') return '';
  if (node.callee.type === 'MemberExpression') return node.callee.property.name ?? '';
  return node.callee.type === 'Identifier' ? node.callee.name : '';
}

/** Waits, throws and `expect*`/`assert*` helper calls are claims too. */
function callClaim(node: Node, place: Place, slice: Slice): Claim | undefined {
  const thrown = node.type === 'ThrowStatement';
  const name = calledName(node);
  const helper = node.callee?.type === 'Identifier' && /^(?:expect|assert)[A-Z]/.test(name);
  if (!thrown && !helper && !WAITER.test(name)) return undefined;
  const args = (thrown ? [node.argument] : node.arguments) as Node[];
  return {
    matcher: thrown ? 'throw' : name,
    kind: 'call',
    negated: false,
    args: thrown || helper ? [] : args.map(canon),
    literals: literalsOf(args),
    message: '',
    options: '',
    awaited: thrown || place.awaited,
    guards: place.guards,
    subject: canon(node.callee?.object),
    subjectSource: slice(node.callee?.object),
    literalSubject: false,
    shown: slice(node).replace(/\s+/g, ' ').slice(0, 160),
    argSource: args.map(slice).join(),
  };
}

function claimOf(node: Node, ancestors: readonly Node[], depth: number, source: string) {
  const slice: Slice = (n) => (n ? source.slice(n.start, n.end) : '');
  const chain = chainOf(node);
  if (chain) return matcherClaim(node, chain, placeOf(ancestors, depth), slice);
  return callClaim(node, placeOf(ancestors, depth), slice);
}

/** An argument that only sets a matcher timeout; timeouts are compared apart. */
function hasTimeout(node: Node): boolean {
  return (
    node.type === 'ObjectExpression' &&
    node.properties.length === 1 &&
    node.properties[0].key?.name === 'timeout'
  );
}

function controlOf(node: Node, ancestors: readonly Node[], source: string): string[] {
  const slice = (n: Node): string => source.slice(n.start, n.end).replace(/\s+/g, ' ');
  const out: string[] = [];
  if (node.type === 'CallExpression') {
    const name = dotted(node.callee);
    if (MODIFIER.test(name) && TEST_CALL.test(name.replace(MODIFIER, '') || 'test')) {
      out.push(
        `modifier ${name}(${node.arguments.filter((a: Node) => !isFunction(a)).map(slice)})`,
      );
    }
    if (name.endsWith('describe.configure') || name === 'expect.configure') {
      out.push(`modifier ${slice(node)}`);
    }
    if (node.callee.property?.name === 'waitForTimeout') {
      out.push(`wait ${slice(node.arguments[0])}`);
    }
    if (name === 'settle' && node.arguments[2]) out.push(`wait ${slice(node.arguments[2])}`);
    if (node.callee.property?.name === 'forEach') out.push(`data ${slice(node.callee.object)}`);
  }
  if (node.type === 'ObjectProperty' && node.key.name === 'timeout') {
    out.push(`timeout ${slice(node.value)}`);
  }
  if (node.type === 'ObjectProperty' && node.key.name === 'tag')
    out.push(`tag ${slice(node.value)}`);
  if (node.type === 'ForOfStatement' || node.type === 'ForInStatement') {
    out.push(`data ${slice(node.right)}`);
  }
  if ((node.type === 'ForStatement' || node.type === 'WhileStatement') && node.test) {
    out.push(`data ${slice(node.test)}`);
  }
  if (node.type === 'ReturnStatement' && !node.argument) out.push('return');
  if (
    node.type === 'VariableDeclarator' &&
    ancestors.length <= 3 &&
    /^(?:Array|Object)Expression$/.test(node.init?.type ?? '')
  ) {
    out.push(`data ${slice(node)}`);
  }
  return out;
}

export function scopes(source: string): Map<string, Scope> {
  const ast = parseTs(source);
  const names = new Map<Node, string>();
  const seen = new Map<string, number>();
  walk(ast, (node, ancestors) => {
    const title = testTitle(node, source);
    if (title === undefined) return;
    const path = ancestors.map((a) => describeTitle(a, source)).filter(Boolean);
    const name = `test ${[...path, title].join(' > ')}`;
    const n = (seen.get(name) ?? 0) + 1;
    seen.set(name, n);
    names.set(node, n > 1 ? `${name} #${n}` : name);
  });

  const out = new Map<string, Scope>();
  const at = (name: string): Scope => {
    let scope = out.get(name);
    if (!scope) {
      scope = { claims: [], controls: [] };
      out.set(name, scope);
    }
    return scope;
  };
  for (const name of names.values()) at(name);
  walk(ast, (node, ancestors) => {
    const { name, depth } = scopeOf(ancestors, names);
    const claim = claimOf(node, ancestors, depth, source);
    if (claim) at(name).claims.push(claim);
    const controls = controlOf(node, ancestors, source);
    if (controls.length) at(name).controls.push(...controls);
  });
  return out;
}

const signature = (c: Claim): string =>
  [c.kind, c.negated, c.matcher, ...c.args, c.message, c.options, c.awaited, c.guards].join(
    '\u0001',
  );

/** The one difference a conversion may make: a value read by `evaluate` becomes a locator matcher
 * with the same literal. Each matcher accepts only the read it replaces. */
const MATCHER_READS: Readonly<Record<string, RegExp>> = {
  toBeFocused: /document\.activeElement/,
  toBeChecked: /\.checked\b/,
  toHaveCSS: /getComputedStyle/,
  toHaveValue: /\.value\b/,
  toHaveAttribute: /(?:get|has)Attribute|\.dataset\b/,
  toHaveText: /textContent|innerText/,
  toContainText: /textContent|innerText/,
  toHaveCount: /\.length\b/,
};

function allowed(before: Claim, after: Claim): boolean {
  const read = MATCHER_READS[after.matcher];
  if (!read?.test(before.subjectSource) || !before.subjectSource.includes('evaluate')) return false;
  if (!after.awaited || after.guards > before.guards || before.message !== after.message) {
    return false;
  }
  const want = JSON.parse(before.literals) as string[];
  const have = JSON.parse(after.literals) as string[];
  if (after.matcher === 'toBeFocused' || after.matcher === 'toBeChecked') {
    const positive = before.negated === (want[0] === 'false');
    return before.matcher === 'toBe' && positive !== after.negated;
  }
  if (before.negated !== after.negated) return false;
  if (!/^(?:toBe|toEqual|toStrictEqual|toContain|toHaveLength)$/.test(before.matcher)) return false;
  if (before.matcher === 'toContain' && !/Contain/.test(after.matcher)) return false;
  return want.length > 0 && want.every((l) => have.includes(l));
}

export interface Difference {
  fail: boolean;
  scope: string;
  message: string;
}

function take<T>(list: T[], pred: (item: T) => boolean): T | undefined {
  const i = list.findIndex(pred);
  return i < 0 ? undefined : list.splice(i, 1)[0];
}

function compareClaims(scope: string, before: Claim[], after: Claim[]): Difference[] {
  const out: Difference[] = [];
  const fail = (message: string) => out.push({ fail: true, scope, message });
  const note = (message: string) => out.push({ fail: false, scope, message });
  const left = [...after];
  const pairs: [Claim, Claim][] = [];
  const open: Claim[] = [];
  for (const b of before) {
    const a = take(left, (x) => signature(x) === signature(b) && x.subject === b.subject);
    if (a) pairs.push([b, a]);
    else open.push(b);
  }
  const lost: Claim[] = [];
  for (const b of open) {
    // Same claim on a value read another way.
    const a = take(left, (x) => signature(x) === signature(b));
    if (!a) {
      lost.push(b);
      continue;
    }
    pairs.push([b, a]);
    if (a.literalSubject && !b.literalSubject) fail(`subject became a constant: ${a.shown}`);
    else note(`subject changed: ${b.shown}  ->  ${a.shown}`);
  }
  for (const b of lost) {
    const same = (x: Claim) => x.matcher === b.matcher && x.negated === b.negated;
    // A converted read inside an expected value.
    const reread = take(
      left,
      (x) =>
        same(x) &&
        b.argSource.includes('.evaluate') &&
        x.literals === b.literals &&
        x.kind === b.kind &&
        x.message === b.message &&
        x.subject === b.subject &&
        x.awaited === b.awaited &&
        x.guards <= b.guards,
    );
    if (reread) {
      note(`expected value read another way: ${b.shown}  ->  ${reread.shown}`);
      continue;
    }
    const converted = take(left, (x) => allowed(b, x));
    if (converted) {
      note(`allowed, evaluate compare to locator matcher: ${b.shown}  ->  ${converted.shown}`);
      continue;
    }
    const near = left.find((x) => x.matcher === b.matcher || x.subject === b.subject);
    fail(`claim lost or changed: ${b.shown}${near ? `  ->  ${near.shown}` : ''}`);
  }
  for (const a of left) note(`claim added: ${a.shown}`);

  const order = pairs
    .map(([b, a]) => [before.indexOf(b), after.indexOf(a)] as const)
    .sort((x, y) => x[0] - y[0]);
  // Equal claims are interchangeable; only a different claim moving past another counts.
  for (let i = 1; i < order.length; i++) {
    const [prev, next] = [order[i - 1], order[i]] as [readonly number[], readonly number[]];
    const a = after[next[1] as number] as Claim;
    const b = after[prev[1] as number] as Claim;
    if ((next[1] as number) < (prev[1] as number) && signature(a) !== signature(b)) {
      fail(`claims reordered around: ${a.shown}`);
    }
  }
  return out;
}

function compareControls(scope: string, before: string[], after: string[]): Difference[] {
  const left = [...after];
  const gone = before.filter((c) => take(left, (x) => x === c) === undefined);
  const out: Difference[] = [];
  const add = (fail: boolean, message: string) => out.push({ fail, scope, message });
  // A wait that became a settle without time, a lower timeout and the web tag are expected.
  for (const c of gone) add(!/^(?:wait|timeout|tag) /.test(c), `removed ${c}`);
  for (const c of left) {
    const [kind, value] = [c.split(' ')[0] as string, Number(c.slice(c.indexOf(' ') + 1))];
    const lowered = gone.some(
      (g) => g.startsWith(`${kind} `) && value < Number(g.slice(kind.length + 1)),
    );
    add(!(kind === 'tag' || ((kind === 'timeout' || kind === 'wait') && lowered)), `added ${c}`);
  }
  return out;
}

export function compareSources(before: string, after: string): Difference[] {
  const was = scopes(before);
  const now = scopes(after);
  const out: Difference[] = [];
  const empty: Scope = { claims: [], controls: [] };
  for (const [name, scope] of was) {
    const next = now.get(name);
    if (!next && name.startsWith('test ')) {
      out.push({ fail: true, scope: name, message: 'test is gone' });
      continue;
    }
    out.push(...compareClaims(name, scope.claims, (next ?? empty).claims));
    out.push(...compareControls(name, scope.controls, (next ?? empty).controls));
  }
  for (const [name, scope] of now) {
    if (was.has(name)) continue;
    out.push({ fail: false, scope: name, message: `new, ${scope.claims.length} claims` });
    out.push(
      ...compareControls(name, [], scope.controls).filter((d) => d.message.includes('modifier')),
    );
  }
  return out;
}

function main(argv: string[]): number {
  const [base, ...only] = argv;
  if (!base) {
    console.error('usage: compare.ts <base> [file...]');
    return 2;
  }
  const files = only.length
    ? only
    : git(['diff', '--name-only', '--no-renames', base, '--', ...SCOPE])
        .split('\n')
        .filter((f) => f.endsWith('.ts'));
  let fails = 0;
  let notes = 0;
  for (const file of files) {
    if (!gitOk(['cat-file', '-e', `${base}:${file}`])) continue;
    const before = git(['show', `${base}:${file}`]);
    const path = join(ROOT, file);
    const after = existsSync(path) ? readFileSync(path, 'utf8') : '';
    for (const d of compareSources(before, after)) {
      if (d.fail) fails++;
      else notes++;
      console.log(`${d.fail ? 'FAIL' : 'note'} ${file} › ${d.scope}: ${d.message}`);
    }
  }
  console.log(`compare: ${files.length} files, ${fails} failures, ${notes} notes`);
  return fails ? 1 : 0;
}

if (import.meta.main) process.exit(main(process.argv.slice(2)));
