import type { UiLocator, UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import type { MarkNode } from '@workbench/testing/ui/driver/host';
import { driverOf } from '@workbench/testing/ui/driver/ops';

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

export const setPseudoLocale = (page: UiPage): Promise<void> => driverOf(page).pseudoLocale();

/** Fails on any text, aria-label, title or placeholder under `locator` with a letter outside `⟦…⟧`;
 * Reka renders tooltips twice. */
export async function expectCatalogText(
  locator: UiLocator,
  options: CatalogTextOptions = {},
): Promise<void> {
  const driver = driverOf(locator.page());
  // Every match; one match keeps the wait.
  const count = await locator.count();
  const roots = count > 1 ? Array.from({ length: count }, (_, i) => locator.nth(i)) : [locator];
  const offenders: Offender[] = [];
  for (const root of roots) {
    offenders.push(...markOffenders(await driver.markTree(root), options.allow ?? []));
  }
  expectNone(offenders);
}

function expectNone(offenders: Offender[]): void {
  expect(
    offenders.map((o) => `${o.where}: ${JSON.stringify(o.value)}`),
    'text outside the catalog (pseudo-locale marker missing)',
  ).toEqual([]);
}
