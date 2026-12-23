/**
 * N28, the driver-neutral spec rule: a spec under `tests/ui` names no browser. No
 * `@playwright/test` import, no page script, route or raw timeout, no XPath, no class or tag
 * selector (`parts.ts` owns those). A raw web escape hatch sits in a helper or a test tagged
 * `@web`, so that a test that runs on every driver reads as one.
 */
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { ROOT } from '../dedup/config';
import { dotted, lineOf, type Node, parseTs, walk } from './astWalk';

/** Members that only a browser has. */
const BROWSER_MEMBERS = new Set([
  'addInitScript',
  'addScriptTag',
  'addStyleTag',
  'evaluate',
  'evaluateAll',
  'evaluateHandle',
  'exposeFunction',
  'newCDPSession',
  'route',
  'routeFromHAR',
  'unroute',
  'waitForFunction',
  'waitForTimeout',
]);

/** `webOnly.ts` hatches that take a page script or a browser-only object. */
const RAW_WEB = new Set(['cdpSession', 'webEval', 'webEvalAll', 'webInitScript', 'webRoute']);

const TEST_CALL = /^(?:\w*[tT]est)(?:\.(?:only|fixme|fail|slow))?$/;
const DESCRIBE_CALL = /(?:^|\.)describe(?:\.(?:only|fixme|serial|parallel))*$/;

const HTML_TAGS = new Set(
  (
    'a abbr article aside audio b body br button canvas caption code col colgroup dd del details ' +
    'dialog div dl dt em fieldset figure footer form h1 h2 h3 h4 h5 h6 head header hr html i ' +
    'iframe img input ins kbd label legend li main mark menu meter nav ol optgroup option output ' +
    'p path picture pre progress rect s samp section select small source span strong style sub ' +
    'summary sup svg table tbody td template textarea tfoot th thead time tr u ul video circle g'
  ).split(' '),
);

/** The class and tag names one selector string uses, Playwright's own engines included. */
export function cssNames(selector: string): string[] {
  const found: string[] = [];
  for (const raw of selector.split('>>')) {
    const part = raw.trim().replace(/^css=/, '');
    if (/^(?:text|role|id|data-testid|nth|visible|internal:[\w-]+)=/.test(part)) continue;
    // Strings and attribute blocks hold dots and words that are no CSS names.
    const bare = part.replace(/(["'])(?:\\.|(?!\1).)*\1/g, '""').replace(/\[[^\]]*\]/g, '[]');
    for (const m of bare.matchAll(/(?<![\w\\])\.(-?[A-Za-z_][\w-]*)/g)) found.push(`.${m[1]}`);
    for (const m of bare.matchAll(/(?:^|[\s>+~,(])([a-z][a-z0-9]*)(?![\w-])(?!\s*=)/g)) {
      if (HTML_TAGS.has(m[1] ?? '')) found.push(m[1] ?? '');
    }
  }
  return found;
}

export const isXPath = (selector: string): boolean =>
  /^(?:xpath=|\/\/|\.\.(?:\/|$))/.test(selector.trim()) || />>\s*(?:xpath=|\.\.)/.test(selector);

/** Source of a string or template argument, expressions replaced by an inert placeholder. */
export function selectorText(node: Node | undefined): string | undefined {
  if (!node) return undefined;
  if (node.type === 'StringLiteral') return node.value;
  if (node.type !== 'TemplateLiteral') return undefined;
  let out = '';
  node.quasis.forEach((quasi: Node, i: number) => {
    out += quasi.value.cooked ?? quasi.value.raw;
    if (i < node.expressions.length) out += /["'=]$/.test(out) ? 'x' : '[x]';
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

const isWebTagged = (source: string, call: Node): boolean => {
  const details = call.arguments[1] as Node | undefined;
  if (details?.type !== 'ObjectExpression') return false;
  return /\btag\s*:[^\n]*['"]@web['"]/.test(source.slice(details.start, details.end));
};

/** Raw web calls written in the body of a test that every driver runs. */
function untaggedRawWeb(source: string, program: Node): Node[] {
  const tagged: Node[] = [];
  const tests: Node[] = [];
  walk(program, (node) => {
    if (node.type !== 'CallExpression') return;
    const callee = dotted(node.callee);
    if (DESCRIBE_CALL.test(callee) || TEST_CALL.test(callee)) {
      if (isWebTagged(source, node)) tagged.push(node);
      else if (TEST_CALL.test(callee)) tests.push(node);
    }
  });
  const within = (outer: Node, inner: Node): boolean =>
    outer.start <= inner.start && inner.end <= outer.end;
  const found: Node[] = [];
  for (const test of tests) {
    if (tagged.some((t) => within(t, test))) continue;
    walk(test, (node) => {
      if (node.type === 'CallExpression' && RAW_WEB.has(dotted(node.callee))) found.push(node);
    });
  }
  return found;
}

export function specNeutralHits(source: string): NeutralHit[] {
  const hits: NeutralHit[] = [];
  const hit = (node: Node, message: string): void => {
    hits.push({ line: lineOf(source, node.start), message });
  };
  const program = parseTs(source);
  for (const node of untaggedRawWeb(source, program)) {
    hit(node, `'${dotted(node.callee)}' in an untagged test; move it to a helper or tag it @web`);
  }
  walk(program, (node) => {
    if (node.type === 'ImportDeclaration' && node.source.value === '@playwright/test') {
      hit(node, "imports '@playwright/test'; use the driver's api and expect modules");
    }
    if (node.type === 'TSImportType' && node.source?.value === '@playwright/test') {
      hit(node, "names a '@playwright/test' type; use the driver's api module");
    }
    if (node.type === 'MemberExpression' && BROWSER_MEMBERS.has(node.property.name)) {
      hit(node, `'${node.property.name}' needs a browser`);
    }
    if (node.type === 'StringLiteral' && node.value === 'REASON?') {
      hit(node, 'settle reason marker left by the codemod; write the reason');
    }
    if (node.type !== 'CallExpression') return;
    const callee = dotted(node.callee);
    const title = selectorText(node.arguments[0] as Node | undefined);
    if (title?.endsWith(' @web') && (TEST_CALL.test(callee) || DESCRIBE_CALL.test(callee))) {
      hit(node, "'@web' in a title; use the `tag` option");
    }
    if (callee === 'onWeb' || callee === 'webPage') {
      hit(node, `'${callee}' escapes the driver; a support helper may, a spec may not`);
    }
    const selector = selectorText(selectorArg(node));
    if (selector === undefined) return;
    if (isXPath(selector)) hit(node, `XPath selector '${selector}'`);
    else {
      const names = cssNames(selector);
      if (names.length > 0) {
        hit(node, `class or tag selector (${names.join(' ')}); use a test id or part()`);
      }
    }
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
