/**
 * N28, the neutral spec rule: a spec under `tests/ui` names no browser and cannot see its
 * driver. No `@playwright/test` import, no page script, route or raw timeout, no XPath, no class,
 * id or tag selector (`parts.ts` owns those). A `driver/helpers.ts` helper not named neutral here
 * sits in a support helper. No tag exempts a test.
 */
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import {
  compoundsOf,
  splitTopLevel,
} from '../../packages/workbench/src/testing/ui/driver/selectorSyntax';
import { ROOT } from '../dedup/config';
import { dotted, lineOf, type Node, parseTs, walk } from './astWalk';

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

/** The `driver/helpers.ts` helpers a test may call. */
const PORTABLE_HELPERS = new Set([
  'appNow',
  'classList',
  'clipboardWrites',
  'dividerDrawn',
  'domClick',
  'fileIcon',
  'insideAt',
  'isMacUserAgent',
  'lastClipboardWrite',
  'pasteText',
  'recordClipboard',
  'windowEvent',
]);

const HELPERS_MODULE = 'packages/workbench/src/testing/ui/driver/helpers.ts';

/** Read from the module, so a helper added there is refused until it is named neutral here. */
const RAW_WEB: ReadonlySet<string> = new Set(
  [
    ...readFileSync(join(ROOT, HELPERS_MODULE), 'utf8').matchAll(
      /^export (?:async )?(?:function|const) (\w+)/gm,
    ),
  ]
    .map((m) => m[1] as string)
    .filter((name) => !PORTABLE_HELPERS.has(name)),
);

/** Names a spec may not take from anywhere: they read the driver or drain its failures. */
const DRIVER_NAMES = new Set(['addMockScript', 'inMockPage', 'report']);

const TEST_CALL = /^(?:\w*[tT]est)(?:\.(?:only|fixme|fail|slow))?$/;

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

const within = (outer: Node, inner: Node): boolean =>
  outer.start <= inner.start && inner.end <= outer.end;

/** Raw web calls written in the body of a test. */
function rawWeb(program: Node): Node[] {
  const tests: Node[] = [];
  walk(program, (node) => {
    if (node.type === 'CallExpression' && TEST_CALL.test(dotted(node.callee))) tests.push(node);
  });
  const found: Node[] = [];
  walk(program, (node) => {
    if (node.type !== 'CallExpression' || !RAW_WEB.has(dotted(node.callee))) return;
    if (tests.some((test) => within(test, node))) found.push(node);
  });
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
  if (node.type === 'StringLiteral' && node.value === 'REASON?') {
    out.push('settle reason marker left by the codemod; write the reason');
  }
  return out;
}

function callMessages(node: Node, constants: ReadonlyMap<string, Node>): string[] {
  const out: string[] = [];
  const callee = dotted(node.callee);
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

function selectorMessage(selector: string | undefined): string | undefined {
  if (selector === undefined) return undefined;
  if (isXPath(selector)) return `XPath selector '${selector}'`;
  const names = cssNames(selector);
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
  for (const node of rawWeb(program)) {
    hit(node, `'${dotted(node.callee)}' in a spec; move it to a support helper`);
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
    const selector = selectorMessage(selectorText(selectorArg(node), constants));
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
