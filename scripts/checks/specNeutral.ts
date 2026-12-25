/**
 * N28, the driver-neutral spec rule: a spec under `tests/ui` names no browser and cannot see its
 * driver. No `@playwright/test` import, no page script, route or raw timeout, no XPath, no class,
 * id or tag selector (`parts.ts` owns those). A `webOnly.ts` helper that is web by nature sits in a
 * helper or a test tagged `@web`, so that a test that runs on every driver reads as one.
 */
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import {
  compoundsOf,
  splitTopLevel,
} from '../../packages/workbench/src/testing/ui/driver/selectorSyntax';
import { ROOT } from '../dedup/config';
import { dotted, lineOf, type Node, parseTs, walk } from './astWalk';
import { DESKTOP_TAG, WEB_TAG } from './webTag';

/** Members that only a browser has. */
const BROWSER_MEMBERS = new Set([
  'addInitScript',
  'addScriptTag',
  'addStyleTag',
  'dispatchEvent',
  'evaluate',
  'evaluateAll',
  'evaluateHandle',
  'exposeFunction',
  'newCDPSession',
  'route',
  'routeFromHAR',
  'setContent',
  'unroute',
  'waitForFunction',
  'waitForTimeout',
]);

/** The `webOnly.ts` helpers an untagged test may call: they answer on every driver, or another
 * driver is to serve them and they throw there until it does. Each other one is web by nature. */
const PORTABLE_HELPERS = new Set([
  'appNow',
  'classList',
  'debugShot',
  'dividerDrawn',
  'fileIcon',
  'isMacUserAgent',
  'lastClipboardWrite',
  'recordClipboard',
  // Another driver is still to serve these.
  'domClick',
  'insideAt',
  'pasteText',
  'selectedText',
  'storedItem',
  'windowEvent',
]);

const WEB_ONLY_MODULE = 'packages/workbench/src/testing/ui/webOnly.ts';

/** Read from the module, so a helper added there is refused until it is named neutral here. */
const RAW_WEB: ReadonlySet<string> = new Set(
  [
    ...readFileSync(join(ROOT, WEB_ONLY_MODULE), 'utf8').matchAll(
      /^export (?:async )?(?:function|const) (\w+)/gm,
    ),
  ]
    .map((m) => m[1] as string)
    .filter((name) => !PORTABLE_HELPERS.has(name)),
);

/** Names a spec may not take from anywhere: they read the driver or drain its failures. */
const DRIVER_NAMES = new Set(['addMockScript', 'inMockPage', 'report']);
const DRIVER_ENV = 'KIRA_UI_DRIVER';

export const TEST_CALL = /^(?:\w*[tT]est)(?:\.(?:only|fixme|fail|slow))?$/;
export const DESCRIBE_CALL = /(?:^|\.)describe(?:\.(?:only|fixme|serial|parallel))*$/;

const HTML_TAGS = new Set(
  (
    'a abbr article aside audio b body br button canvas caption code col colgroup dd del details ' +
    'dialog div dl dt em fieldset figure footer form h1 h2 h3 h4 h5 h6 head header hr html i ' +
    'iframe img input ins kbd label legend li main mark menu meter nav ol optgroup option output ' +
    'p path picture pre progress rect s samp section select small source span strong style sub ' +
    'summary sup svg table tbody td template textarea tfoot th thead time tr u ul video circle g'
  ).split(' '),
);

/** Stands for an id the spec reads at run time, such as the one an ARIA attribute names. */
const RUNTIME_ID = 'kira-runtime-id';

/** The class, id and tag names one selector string uses, Playwright's own engines included. */
export function cssNames(selector: string): string[] {
  const found: string[] = [];
  for (const raw of splitTopLevel(selector, '>>')) {
    const part = raw.replace(/^css=/, '');
    if (/^(?:text|role|id|data-testid|nth|visible|internal:[\w-]+)=/.test(part)) continue;
    let compounds: ReturnType<typeof compoundsOf>;
    try {
      compounds = compoundsOf(part);
    } catch {
      found.push(`unreadable '${part}'`);
      continue;
    }
    for (const { tags, attributes } of compounds) {
      found.push(...tags.filter((tag) => HTML_TAGS.has(tag)));
      for (const { name, value, form } of attributes) {
        if (form === 'class') found.push(`.${value}`);
        else if (form === 'id') {
          if (value !== RUNTIME_ID) found.push(`#${value}`);
        } else if (name === 'class' || name === 'id') found.push(`[${name}]`);
      }
    }
  }
  return found;
}

export const isXPath = (selector: string): boolean =>
  /^(?:xpath=|\/\/|\.\.(?:\/|$))/.test(selector.trim()) || />>\s*(?:xpath=|\.\.)/.test(selector);

/** The string constants of one file, by name. */
function constantsOf(program: Node): Map<string, Node> {
  const out = new Map<string, Node>();
  walk(program, (node) => {
    if (node.type !== 'VariableDeclaration' || node.kind !== 'const') return;
    for (const { id, init } of node.declarations as Node[]) {
      if (id.type !== 'Identifier' || !init) continue;
      if (init.type === 'StringLiteral' || init.type === 'TemplateLiteral') out.set(id.name, init);
    }
  });
  return out;
}

/** Text of a string or template argument, or of a constant of the file holding one. Another
 * expression becomes an inert placeholder. */
export function selectorText(
  node: Node | undefined,
  constants: ReadonlyMap<string, Node> = new Map(),
  seen: ReadonlySet<string> = new Set(),
): string | undefined {
  if (!node) return undefined;
  if (node.type === 'StringLiteral') return node.value;
  if (node.type === 'Identifier') {
    const value = constants.get(node.name);
    if (!value || seen.has(node.name)) return undefined;
    return selectorText(value, constants, new Set([...seen, node.name]));
  }
  if (node.type !== 'TemplateLiteral') return undefined;
  let out = '';
  node.quasis.forEach((quasi: Node, i: number) => {
    out += quasi.value.cooked ?? quasi.value.raw;
    if (i >= node.expressions.length) return;
    const known = selectorText(node.expressions[i], constants, seen);
    out += known ?? (out.endsWith('#') ? RUNTIME_ID : /["'=]$/.test(out) ? 'x' : '[x]');
  });
  return out;
}

/** The selector argument of a call that takes one, else undefined. */
export function selectorArg(call: Node): Node | undefined {
  if (call.callee.type !== 'MemberExpression') return undefined;
  const name = call.callee.property.name;
  const args = call.arguments as Node[];
  if (['locator', 'waitForSelector', 'frameLocator', '$', '$$', 'dragAndDrop'].includes(name)) {
    return args[0];
  }
  // `page.click(selector)`; on a locator the same names take no selector.
  const onPage = /(?:^|\.)(?:page|window|w|p)$/i.test(dotted(call.callee.object));
  if (onPage && ['click', 'dblclick', 'hover', 'fill', 'press', 'selectOption'].includes(name)) {
    return args[0];
  }
  return undefined;
}

export interface NeutralHit {
  line: number;
  message: string;
}

/** Whether a test or describe call carries the web tag, in its details or its title. A tag that
 * is no literal counts, so none hides behind a name. */
function isTagged(call: Node, wanted: RegExp, opaque: boolean): boolean {
  if (wanted.test(selectorText(call.arguments[0]) ?? '')) return true;
  const details = call.arguments[1] as Node | undefined;
  if (details?.type !== 'ObjectExpression') return false;
  const tag = (details.properties as Node[]).find((p) => p.key?.name === 'tag');
  if (!tag) return false;
  const values: Node[] = tag.value.type === 'ArrayExpression' ? tag.value.elements : [tag.value];
  return values.some((v) => (v.type === 'StringLiteral' ? wanted.test(v.value) : opaque));
}

/** A tag that cannot be read counts as `@web`, the one the lock caps hardest. */
export const isWebTagged = (call: Node): boolean => isTagged(call, WEB_TAG, true);
export const isDesktopTagged = (call: Node): boolean => isTagged(call, DESKTOP_TAG, false);

/** Raw web calls written in the body of a test that every driver runs. */
const within = (outer: Node, inner: Node): boolean =>
  outer.start <= inner.start && inner.end <= outer.end;

/** The calls a browser alone runs: each tagged `test` or `describe`. */
function webScopes(program: Node): Node[] {
  const scopes: Node[] = [];
  walk(program, (node) => {
    if (node.type !== 'CallExpression') return;
    const callee = dotted(node.callee);
    if ((DESCRIBE_CALL.test(callee) || TEST_CALL.test(callee)) && isWebTagged(node)) {
      scopes.push(node);
    }
  });
  return scopes;
}

function untaggedRawWeb(program: Node, tagged: readonly Node[]): Node[] {
  const tests: Node[] = [];
  walk(program, (node) => {
    if (node.type !== 'CallExpression') return;
    if (TEST_CALL.test(dotted(node.callee)) && !isWebTagged(node)) tests.push(node);
  });
  const found: Node[] = [];
  for (const test of tests) {
    if (tagged.some((t) => within(t, test))) continue;
    walk(test, (node) => {
      if (node.type === 'CallExpression' && RAW_WEB.has(dotted(node.callee))) found.push(node);
    });
  }
  return found;
}

function memberName(node: Node, constants: ReadonlyMap<string, Node>): string | undefined {
  if (!node.computed) return node.property.name;
  return selectorText(node.property, constants);
}

/** What a node breaks by being there. */
function nodeMessages(node: Node, constants: ReadonlyMap<string, Node>): string[] {
  const out: string[] = [];
  if (node.type === 'ImportDeclaration' && node.source.value === '@playwright/test') {
    out.push("imports '@playwright/test'; use the driver's api and expect modules");
  }
  if (node.type === 'TSImportType' && node.source?.value === '@playwright/test') {
    out.push("names a '@playwright/test' type; use the driver's api module");
  }
  const member = node.type === 'MemberExpression' ? memberName(node, constants) : undefined;
  if (member && member !== 'dispatchEvent' && BROWSER_MEMBERS.has(member)) {
    out.push(`'${member}' needs a browser`);
  }
  if (node.type === 'ImportSpecifier' && DRIVER_NAMES.has(node.imported.name)) {
    const name = node.imported.name;
    out.push(`'${name}' shows a spec its driver; a support helper may, a spec may not`);
  }
  const named = node.type === 'Identifier' ? node.name : undefined;
  if (named === DRIVER_ENV || (node.type === 'StringLiteral' && node.value === DRIVER_ENV)) {
    out.push(`'${DRIVER_ENV}': a spec may not see its driver`);
  }
  if (node.type === 'StringLiteral' && node.value === 'REASON?') {
    out.push('settle reason marker left by the codemod; write the reason');
  }
  return out;
}

function callMessages(node: Node, constants: ReadonlyMap<string, Node>): string[] {
  const out: string[] = [];
  const callee = dotted(node.callee);
  const title = selectorText(node.arguments[0] as Node | undefined, constants);
  if (title?.endsWith(' @web') && (TEST_CALL.test(callee) || DESCRIBE_CALL.test(callee))) {
    out.push("'@web' in a title; use the `tag` option");
  }
  if (callee === 'onWeb' || callee === 'webPage') {
    out.push(`'${callee}' escapes the driver; a support helper may, a spec may not`);
  }
  // A DOM `dispatchEvent` takes an `Event` object, Playwright's takes a type name.
  if (
    node.callee.type === 'MemberExpression' &&
    memberName(node.callee, constants) === 'dispatchEvent' &&
    node.arguments[0]?.type !== 'NewExpression'
  ) {
    out.push("'dispatchEvent' needs a browser");
  }
  return out;
}

/** A tagged test may probe ids and `[class]` / `[id]` markup; class selectors stay with parts. */
function selectorMessage(selector: string | undefined, inWeb: boolean): string | undefined {
  if (selector === undefined) return undefined;
  if (isXPath(selector)) return `XPath selector '${selector}'`;
  const names = cssNames(selector).filter((name) => !(inWeb && /^(?:#|\[)/.test(name)));
  if (names.length === 0) return undefined;
  return `class, id or tag selector (${names.join(' ')}); use a test id or part()`;
}

export function specNeutralHits(source: string): NeutralHit[] {
  const hits: NeutralHit[] = [];
  const hit = (node: Node, message: string): void => {
    hits.push({ line: lineOf(source, node.start), message });
  };
  const program = parseTs(source);
  const constants = constantsOf(program);
  const tagged = webScopes(program);
  for (const node of untaggedRawWeb(program, tagged)) {
    hit(node, `'${dotted(node.callee)}' in an untagged test; move it to a helper or tag it @web`);
  }
  walk(program, (node) => {
    for (const message of nodeMessages(node, constants)) hit(node, message);
    if (node.type === 'ObjectPattern') {
      for (const property of node.properties as Node[]) {
        const name: string = property.key?.name ?? property.key?.value ?? '';
        if (BROWSER_MEMBERS.has(name)) hit(property, `'${name}' needs a browser`);
      }
    }
    if (node.type !== 'CallExpression') return;
    for (const message of callMessages(node, constants)) hit(node, message);
    const inWeb = tagged.some((scope) => within(scope, node));
    const selector = selectorMessage(selectorText(selectorArg(node), constants), inWeb);
    if (selector) hit(node, selector);
  });
  return hits;
}

const SPEC_ROOT = 'apps/kira-space/tests/ui';

export function specHitsByFile(): Map<string, NeutralHit[]> {
  const out = new Map<string, NeutralHit[]>();
  for (const name of readdirSync(join(ROOT, SPEC_ROOT), { recursive: true, encoding: 'utf8' })) {
    if (!name.endsWith('.spec.ts')) continue;
    const path = `${SPEC_ROOT}/${name}`;
    const hits = specNeutralHits(readFileSync(join(ROOT, path), 'utf8'));
    if (hits.length) out.set(path, hits);
  }
  return out;
}

export function specNeutralViolations(): { path: string; message: string }[] {
  return [...specHitsByFile()].flatMap(([path, hits]) =>
    hits.map((h) => ({ path: `${path}:${h.line}`, message: h.message })),
  );
}
