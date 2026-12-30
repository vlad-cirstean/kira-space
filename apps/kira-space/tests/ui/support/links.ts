import type { UiLocator, UiPage } from '@workbench/testing/ui/driver/api';
import { adeBoard } from './adeV2';
import { IPC } from './ipcChannels';

// Page object for the link strip; the card and add popover render in a portal, so locate them from
// the page.

export const row = (scope: UiPage | UiLocator, target: string): UiLocator =>
  target.startsWith('http')
    ? scope.locator(`[data-testid="ade-links-row"][data-url="${target}"]`)
    : scope.locator('[data-testid="ade-links-row"]', { hasText: target });

export const section = (scope: UiPage | UiLocator, category: string): UiLocator =>
  scope.locator(`[data-testid="ade-links-section"][data-category="${category}"]`);

const cardOf = (scope: UiPage | UiLocator): UiLocator =>
  ('page' in scope ? scope.page() : scope).locator('[data-testid="ade-links-card"]');

/** Right-clicks the row (a plain click opens the link) and returns the open card. */
export async function openCard(scope: UiPage | UiLocator, target: string): Promise<UiLocator> {
  const at = row(scope, target);
  await at.scrollIntoViewIfNeeded();
  await at.click({ button: 'right' });
  const card = cardOf(scope);
  await card.waitFor();
  return card;
}

/** Clicks the row: opens the link in the browser. */
export async function openIn(scope: UiPage | UiLocator, target: string): Promise<void> {
  const at = row(scope, target);
  await at.scrollIntoViewIfNeeded();
  await at.click();
}

/** Opens the add popover with `+`, types the text and presses Enter. */
export async function addLine(page: UiPage, text: string): Promise<void> {
  await page.locator('[data-testid="ade-links-add"]').click();
  const input = page.locator('[data-testid="ade-links-paste"]');
  await input.fill(text);
  await input.press('Enter');
}

export function linkSnapshots(
  links: object,
  artifacts: readonly (FacedInput & { source: string })[],
): { channel: string; response: unknown }[] {
  const board = adeBoard((b) => {
    Object.assign(b.tasks.find((x) => x.id === 'T_alerts') ?? {}, links);
  });
  const listed = artifacts.map((a, i) => ({ ...a, id: a.source === 'user' ? `a_${i}` : '' }));
  return [
    { channel: IPC.adeTaskBoard, response: board },
    { channel: IPC.adeTaskArtifacts, response: { artifacts: listed.map(faced), gaps: [] } },
    { channel: IPC.linkOpenExternal, response: null },
  ];
}

const CATEGORY_OF_KIND: Record<string, string> = {
  changeRequest: 'changeRequest',
  issue: 'issue',
  branch: 'branch',
  deployment: 'deployment',
  doc: 'docs',
  link: 'other',
};

interface FacedInput {
  kind: string;
  title?: string;
  ref?: string;
  url: string;
  repo?: string;
  category?: string;
  face?: unknown;
}

export function faced<T extends FacedInput>(a: T): T & { category: string; face: unknown } {
  const host = a.url ? new URL(a.url).host : '';
  return {
    ...a,
    category: a.category ?? CATEGORY_OF_KIND[a.kind] ?? 'other',
    face: a.face ?? {
      host: host || a.repo,
      hostKind: host ? 'web' : a.repo ? 'repo' : '',
      primary: a.title || a.ref || a.url,
      mono: a.kind === 'branch',
      secondary: '',
    },
  };
}
