import type { UiLocator, UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import type { MarkNode } from '@workbench/testing/ui/driver/host';
import { otherDriver, webPage } from '@workbench/testing/ui/driver/web';
import { webLocator } from '@workbench/testing/ui/webOnly';

// Proves chrome text is catalog-sourced: the pseudo-locale wraps messages as `⟦…⟧`, so a letter
// outside one bypassed `t()`. Test builds only.

/** Data subtrees, not chrome: code, grid cells, editors, terminals, variable chips. */
const SKIP_SUBTREE =
  'pre, code, .font-data, [data-var], .monaco-editor, .ProseMirror, .xterm, .slick-cell, [data-testid$="-shortcut"]';
const SKIP_TAGS = 'script, style, noscript, template';
const TEXT_ATTRIBUTES = ['aria-label', 'title', 'placeholder'] as const;

export interface CatalogTextOptions {
  allow?: RegExp[];
}

interface Offender {
  where: string;
  value: string;
}

/** Marks whose content is data, on a driver that draws no DOM. */
const SKIP_MARKS = /^(editor|terminal-rows|terminal-row)$|-shortcut$/;

function hasBareLetter(value: string, depth: { open: number }): boolean {
  let bare = false;
  for (const ch of value) {
    if (ch === '⟦') depth.open++;
    else if (ch === '⟧') depth.open = Math.max(0, depth.open - 1);
    else if (depth.open === 0 && /\p{L}/u.test(ch)) bare = true;
  }
  return bare;
}

/** The web walk over a mark tree: drawn text, accessible names and placeholders. */
function markOffenders(root: MarkNode, allowed: RegExp[]): Offender[] {
  const found: Offender[] = [];
  const depth = { open: 0 };
  const check = (value: string, where: string, at: { open: number }) => {
    if (hasBareLetter(value, at) && !allowed.some((re) => re.test(value))) {
      found.push({ where, value });
    }
  };
  const visit = (mark: MarkNode) => {
    if (mark.testid && SKIP_MARKS.test(mark.testid)) return;
    // The web walk's `.font-data`.
    if (mark.attrs?.['data-class'] === 'font-data') return;
    const where = mark.testid ?? mark.role ?? 'mark';
    for (const value of [mark.label, mark.placeholder]) {
      if (value?.trim()) check(value.trim(), `name of ${where}`, { open: 0 });
    }
    // A textarea's text is its value, not chrome.
    const typed = mark.role === 'textbox' && mark.value !== undefined;
    for (const child of mark.children ?? []) {
      if (typed) break;
      if ('n' in child) visit(child);
      else if (child.text.trim()) check(child.text.trim(), `text in ${where}`, depth);
    }
  };
  visit(root);
  return found;
}

export async function setPseudoLocale(page: UiPage): Promise<void> {
  const driver = otherDriver(page);
  if (driver) return driver.pseudoLocale();
  const installed = await webPage(page).evaluate(() => {
    const hook = (window as unknown as { __kiraSetLocale?: (locale: 'en' | 'pseudo') => void })
      .__kiraSetLocale;
    if (!hook) return false;
    hook('pseudo');
    return true;
  });
  if (!installed) {
    throw new Error('copyCoverage: window.__kiraSetLocale is missing; use a build:test bundle');
  }
}

/** Fails on any text, aria-label, title or placeholder under `locator` with a letter outside `⟦…⟧`;
 * Reka renders tooltips twice. */
export async function expectCatalogText(
  locator: UiLocator,
  options: CatalogTextOptions = {},
): Promise<void> {
  const driver = otherDriver(locator.page());
  if (driver) {
    // Every match, as the web's `evaluateAll` walks them; one match keeps the wait.
    const count = await locator.count();
    const roots = count > 1 ? Array.from({ length: count }, (_, i) => locator.nth(i)) : [locator];
    const offenders: Offender[] = [];
    for (const root of roots) {
      offenders.push(...markOffenders(await driver.markTree(root), options.allow ?? []));
    }
    expectNone(offenders);
    return;
  }
  const allow = (options.allow ?? []).map((re) => ({ source: re.source, flags: re.flags }));
  const offenders = await webLocator(locator).evaluateAll(
    (roots, args): Offender[] => {
      const allowed = args.allow.map((a) => new RegExp(a.source, a.flags));
      const found: Offender[] = [];
      // Depth spans text nodes in document order: slots and params are sibling nodes, and one node
      // may open or close several levels.
      let depth = 0;
      const hasBareLetter = (value: string): boolean => {
        let bare = false;
        for (const ch of value) {
          if (ch === '⟦') depth++;
          else if (ch === '⟧') depth = Math.max(0, depth - 1);
          else if (depth === 0 && /\p{L}/u.test(ch)) bare = true;
        }
        return bare && !allowed.some((re) => re.test(value));
      };
      const describe = (el: Element): string => {
        const id = el.getAttribute('data-testid');
        return id ? `${el.tagName.toLowerCase()}[data-testid=${id}]` : el.tagName.toLowerCase();
      };
      const scanAttributes = (el: Element): void => {
        // Reka's Switch copies `label[for]` into aria-label at mount, keeping the old locale; the
        // visible label is checked as text.
        const derivedSwitch =
          el.getAttribute('role') === 'switch' &&
          !!el.id &&
          !!el.ownerDocument.querySelector(`label[for="${el.id}"]`);
        for (const name of args.attributes) {
          if (name === 'aria-label' && derivedSwitch) continue;
          const value = el.getAttribute(name)?.trim();
          if (!value) continue;
          const saved = depth;
          depth = 0;
          if (hasBareLetter(value)) found.push({ where: `${name} of ${describe(el)}`, value });
          depth = saved;
        }
      };
      const visit = (node: Node): void => {
        if (node.nodeType === Node.TEXT_NODE) {
          const value = (node.textContent ?? '').trim();
          const parent = node.parentElement;
          if (value && parent && hasBareLetter(value)) {
            found.push({ where: `text in ${describe(parent)}`, value });
          }
          return;
        }
        if (node.nodeType !== Node.ELEMENT_NODE) return;
        const el = node as Element;
        if (el.matches(args.skipTags) || el.matches(args.skipSubtree)) return;
        scanAttributes(el);
        // A textarea's child text is its value, not chrome.
        if (el.tagName === 'TEXTAREA') return;
        for (const child of Array.from(el.childNodes)) visit(child);
      };
      for (const root of roots) {
        depth = 0;
        visit(root);
      }
      return found;
    },
    {
      allow,
      skipSubtree: SKIP_SUBTREE,
      skipTags: SKIP_TAGS,
      attributes: [...TEXT_ATTRIBUTES],
    },
  );
  expectNone(offenders);
}

function expectNone(offenders: Offender[]): void {
  expect(
    offenders.map((o) => `${o.where}: ${JSON.stringify(o.value)}`),
    'text outside the catalog (pseudo-locale marker missing)',
  ).toEqual([]);
}
