import type { UiLocator, UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import { webPage } from '@workbench/testing/ui/driver/web';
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

export async function setPseudoLocale(page: UiPage): Promise<void> {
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
  expect(
    offenders.map((o) => `${o.where}: ${JSON.stringify(o.value)}`),
    'text outside the catalog (pseudo-locale marker missing)',
  ).toEqual([]);
}
