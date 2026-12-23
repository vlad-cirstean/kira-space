/**
 * N28, the driver-neutral spec rule: a spec under `tests/ui` names no browser. No
 * `@playwright/test` import, no page script, route or raw timeout, no XPath, no class or tag
 * selector (`parts.ts` owns those).
 */
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { ROOT, readJson } from '../dedup/config';
import { dotted, lineOf, type Node, parseTs, walk } from './astWalk';
import { type Baseline, type Metrics, raisedMetrics, runRatchet } from './ratchet';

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

export function specNeutralHits(source: string): NeutralHit[] {
  const hits: NeutralHit[] = [];
  const hit = (node: Node, message: string): void => {
    hits.push({ line: lineOf(source, node.start), message });
  };
  walk(parseTs(source), (node) => {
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
/** Hits per unconverted spec, lower-only. Once every spec speaks the driver surface, delete it. */
const BASELINE = join(ROOT, 'scripts', 'checks', 'baselines', 'n28.json');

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

const counts = (found: Map<string, NeutralHit[]>): Metrics =>
  Object.fromEntries([...found].map(([path, hits]) => [path, hits.length]));

/** Specs holding more hits than the baseline allows them; a file without a row is allowed none. */
export function specNeutralViolations(): { path: string; message: string }[] {
  const allowed = existsSync(BASELINE) ? readJson<Baseline>(BASELINE).metrics : {};
  const found = specHitsByFile();
  return raisedMetrics(allowed, counts(found), { strictNew: true }).flatMap((path) =>
    (found.get(path) ?? []).map((h) => ({
      path: `${path}:${h.line}`,
      message: allowed[path] ? `${h.message} (file allows ${allowed[path]})` : h.message,
    })),
  );
}

if (import.meta.main) {
  process.exit(
    await runRatchet({
      name: 'scripts/checks/specNeutral.ts',
      baselinePath: BASELINE,
      measure: async () => ({ metrics: counts(specHitsByFile()) }),
    }),
  );
}
