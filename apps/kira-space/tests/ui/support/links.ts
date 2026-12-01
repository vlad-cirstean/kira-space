import type { Locator, Page } from '@playwright/test';
import { adeBoard } from './adeV2';
import { IPC } from './ipcChannels';

// Page object for the link strip (AdeLinkStrip). The card and the add popover render in a portal, so
// they are located from the page, never from inside the strip.

/** A row by its visible text, or by its link when `target` starts with `http` (the text then holds the path only). */
export const row = (scope: Page | Locator, target: string): Locator =>
  target.startsWith('http')
    ? scope.locator(`[data-testid="ade-links-row"][data-url="${target}"]`)
    : scope.locator('[data-testid="ade-links-row"]', { hasText: target });

/** One category section (Pull requests, Tickets, Branches, Deployments, Docs, Chat, Design, Other). */
export const section = (scope: Page | Locator, category: string): Locator =>
  scope.locator(`[data-testid="ade-links-section"][data-category="${category}"]`);

const cardOf = (scope: Page | Locator): Locator =>
  ('page' in scope ? scope.page() : scope).locator('[data-testid="ade-links-card"]');

/** Right-clicks the row (a plain click opens the link) and returns the open card. */
export async function openCard(scope: Page | Locator, target: string): Promise<Locator> {
  await row(scope, target).click({ button: 'right' });
  const card = cardOf(scope);
  await card.waitFor();
  return card;
}

/** Clicks the row: opens the link in the browser. */
export async function openIn(scope: Page | Locator, target: string): Promise<void> {
  await row(scope, target).click();
}

/** Opens the add popover with `+`, types the text and presses Enter. */
export async function addLine(page: Page, text: string): Promise<void> {
  await page.locator('[data-testid="ade-links-add"]').click();
  const input = page.locator('[data-testid="ade-links-paste"]');
  await input.fill(text);
  await input.press('Enter');
}

/** Boot snapshots for a plan whose task `T_alerts` carries `links`; artifacts get ids when user-made. */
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

/** A hand-built artifact as the backend would send it: category and face filled unless the row has them. */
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
