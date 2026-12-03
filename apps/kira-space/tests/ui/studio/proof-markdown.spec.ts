import type { Page } from '@playwright/test';
import type { ControlSnapshot } from '../../ipc/support/types';
import { expect, studioTest as test } from '../fixtures';
import { IPC } from '../support/ipcChannels';
import { installClipboardSpy } from './support/clipboard';
import {
  MARKDOWN_KEYS,
  markdownControl,
  markdownPendingSession,
  markdownStep,
  markdownText,
  markdownViewStates,
  openProofWindow,
  PENDING_ID,
  pngHeight,
} from './support/proof';

// UI half of the proof-markdown scenario; the Go half is proofflow TestProofMarkdown. Every answer is
// that test's recorded result, so a payload the backend stores is what the window draws here.

const CAPTURE_MS = 60_000;

// biome-ignore lint/suspicious/noExplicitAny: logged bridge args
type Json = Record<string, any>;

const TITLES = ['#1 Errors by service', '#2 Share of 5xx', '#3 Checkout flow', '#4 Pay call'];
const tab = (page: Page, n: number) =>
  page.locator('[data-testid="tab"]', { hasText: TITLES[n - 1] });
const markdown = (page: Page) => page.locator('[data-testid="proof-markdown"]');
const diagram = (page: Page) => markdown(page).locator('[data-testid="proof-diagram"]');
const stepReady = (page: Page) =>
  expect(page.locator('[data-testid="proof-step"][data-ready="true"]').first()).toBeVisible();
const viewStateCalls = (log: { channel: string; args: unknown }[]) =>
  log.filter((c) => c.channel === IPC.proofSetViewState).map((c) => c.args as Json);

/** The table cells of a markdown text, row by row. */
const tableRows = (text: string): string[][] =>
  text
    .split('\n')
    .filter((l) => l.startsWith('|') && !/^\|[\s|-]+\|$/.test(l))
    .map((l) =>
      l
        .slice(1, -1)
        .split('|')
        .map((c) => c.trim()),
    );

const LONG = Array.from({ length: 120 }, (_, i) => `Paragraph ${i + 1}.`).join('\n\n');

async function open(
  relaunch: (
    o: Json,
  ) => Promise<{ window: Page; control: { log(): { channel: string; args: unknown }[] } }>,
  url: string,
  extra: ControlSnapshot[] = [],
  patches: Record<number, Json> = {},
) {
  const out = await relaunch({ control: markdownControl(extra, patches), timezoneId: 'UTC' });
  await openProofWindow(out.window, url);
  await stepReady(out.window);
  return out;
}

test('contract: the table step draws its cells and its bar chart', async ({
  relaunch,
  uiServer,
}) => {
  const { window: page } = await open(relaunch, uiServer.url);
  const icons = page.locator('[data-testid="proof-tabs"] [data-testid="tab"] .codicon-markdown');
  await expect(icons).toHaveCount(4);

  await tab(page, 1).click();
  const rows = tableRows(markdownText('table-bar'));
  const body = markdown(page).locator('table');
  await expect(body.locator('th')).toHaveText(rows[0] as string[]);
  const cells = body.locator('tbody tr');
  await expect(cells).toHaveCount(rows.length - 1);
  for (const [i, row] of rows.slice(1).entries()) {
    await expect(cells.nth(i).locator('td')).toHaveText(row);
  }
  await expect(diagram(page)).toHaveAttribute('data-diagram-type', 'xychart-beta');
  await expect(diagram(page).locator('svg')).toBeVisible();
  // One bar per table row.
  await expect(diagram(page).locator('svg g[class^="bar-plot"] rect')).toHaveCount(rows.length - 1);
  await stepReady(page);
});

test('contract: the pie draws one slice per entry', async ({ relaunch, uiServer }) => {
  const { window: page } = await open(relaunch, uiServer.url);
  await tab(page, 2).click();
  await expect(diagram(page)).toHaveAttribute('data-diagram-type', 'pie');
  const slices = markdownText('pie')
    .split('\n')
    .filter((l) => /^\s+"/.test(l)).length;
  await expect(diagram(page).locator('svg path.pieCircle')).toHaveCount(slices);
  await expect(markdown(page)).toContainText('Share by endpoint.');
  await stepReady(page);
});

test('contract: flowchart and sequence steps draw', async ({ relaunch, uiServer }) => {
  const { window: page } = await open(relaunch, uiServer.url);
  await tab(page, 3).click();
  await expect(diagram(page)).toHaveAttribute('data-diagram-type', 'flowchart');
  await expect(diagram(page).locator('svg text', { hasText: 'Checkout' }).first()).toBeVisible();
  await stepReady(page);

  await tab(page, 4).click();
  await expect(diagram(page)).toHaveAttribute('data-diagram-type', 'sequenceDiagram');
  await expect(diagram(page).locator('svg text', { hasText: 'API' }).first()).toBeVisible();
  await stepReady(page);
});

test('contract: the drawn svg holds no script, image or outside link', async ({
  relaunch,
  uiServer,
}) => {
  const { window: page } = await open(relaunch, uiServer.url);
  await tab(page, 3).click();
  await expect(diagram(page).locator('svg')).toBeVisible();
  await stepReady(page);
  const unsafe = await diagram(page).evaluate((root) => ({
    tags: root.querySelectorAll('script, foreignObject, image, a, iframe').length,
    links: [...root.querySelectorAll('*')].filter((el) =>
      ['href', 'xlink:href'].some((a) => {
        const v = el.getAttribute(a);
        return v !== null && !v.startsWith('#');
      }),
    ).length,
  }));
  expect(unsafe).toEqual({ tags: 0, links: 0 });
});

// Mermaid 12.2.0 fails an image node whose load the CSP blocks, so the window shows its error state
// with the source; the point is that nothing leaves the window.
test('contract: a remote image node is never fetched', async ({ relaunch, uiServer }) => {
  let remote = 0;
  const text =
    'Before.\n\n```mermaid\nflowchart LR\n  I@{ img: "https://example.invalid/x.png" }\n  I --> J\n```';
  const { window: page } = await open(relaunch, uiServer.url, [], { 3: { data: { text } } });
  await page.route('**/example.invalid/**', (route) => {
    remote++;
    return route.abort();
  });
  await tab(page, 3).click();
  await expect(page.locator('[data-testid="proof-diagram-error"]')).toBeVisible();
  await expect(page.locator('[data-testid="proof-diagram-source"]')).toContainText(
    'example.invalid',
  );
  await expect(diagram(page).locator('image')).toHaveCount(0);
  await stepReady(page);
  expect(remote).toBe(0);
});

test('contract: a mermaid block that does not parse shows the message and its source', async ({
  relaunch,
  uiServer,
}) => {
  const text = 'Before.\n\n```mermaid\nflowchart TD\n  A -->\n```';
  const { window: page } = await open(relaunch, uiServer.url, [], { 3: { data: { text } } });
  await tab(page, 3).click();
  const error = page.locator('[data-testid="proof-diagram-error"]');
  await expect(error).toBeVisible();
  await expect(error).toContainText('Diagram does not parse');
  await expect(error).toContainText(/expecting|parse error/i);
  await expect(page.locator('[data-testid="proof-diagram-source"]')).toContainText('flowchart TD');
  await expect(markdown(page)).toContainText('Before.');
  await stepReady(page);
});

test('markdown holding HTML draws it as literal text', async ({ relaunch, uiServer }) => {
  const text = 'Use <b>bold</b> and <img src="https://example.invalid/x.png"> here.';
  const { window: page } = await open(relaunch, uiServer.url, [], { 1: { data: { text } } });
  await tab(page, 1).click();
  await expect(markdown(page)).toContainText('<b>bold</b>');
  await expect(markdown(page).locator('b, img')).toHaveCount(0);
  await stepReady(page);
});

test('contract: scroll persists and restores', async ({ relaunch, uiServer }) => {
  const states = markdownViewStates();
  const saved = states.find((s) => s.ordinal === 1)?.state;
  const { window: page, control } = await open(relaunch, uiServer.url, [], {
    1: { data: { text: LONG } },
  });
  await tab(page, 1).click();
  await expect(markdown(page)).toContainText('Paragraph 120.');
  await markdown(page).evaluate((el) => {
    el.scrollTop = 300;
  });
  await expect.poll(() => viewStateCalls(control.log()).at(-1)?.state.resultScrollTop).toBe(300);

  const { window: reloaded } = await relaunch({
    control: markdownControl([{ channel: IPC.proofViewState, response: states }], {
      1: { data: { text: LONG } },
    }),
    timezoneId: 'UTC',
  });
  await openProofWindow(reloaded, uiServer.url);
  await stepReady(reloaded);
  await expect
    .poll(() => markdown(reloaded).evaluate((el) => el.scrollTop))
    .toBe(saved?.resultScrollTop);
});

test('contract: a pending edit compares the old and new table', async ({ relaunch, uiServer }) => {
  const pending = markdownPendingSession();
  const rev = pending.pending.rev as number;
  const steps = MARKDOWN_KEYS.map((key, i) =>
    markdownStep(PENDING_ID, rev, i + 1, i === 0 ? 'table-bar-new' : key),
  ).concat(
    MARKDOWN_KEYS.map((key, i) => markdownStep(PENDING_ID, pending.current.rev, i + 1, key)),
  );
  const { window: page } = await relaunch({
    control: [
      { channel: IPC.proofWindowTarget, response: { sessionId: PENDING_ID } },
      { channel: IPC.proofSession, response: pending },
      ...steps,
    ],
    timezoneId: 'UTC',
  });
  await openProofWindow(page, uiServer.url);
  await stepReady(page);

  await expect(page.locator('[data-testid="proof-change-step-1"]')).toHaveAttribute(
    'data-diff',
    'changed',
  );
  await page.locator('[data-testid="proof-view-compare"]').click();
  await tab(page, 1).click();
  const oldRows = tableRows(markdownText('table-bar')).length - 1;
  const newRows = tableRows(markdownText('table-bar-new')).length - 1;
  expect(newRows).toBe(oldRows + 1);
  await expect(
    page.locator('[data-testid="proof-compare-old"] [data-testid="proof-markdown"] tbody tr'),
  ).toHaveCount(oldRows);
  const added = page.locator(
    '[data-testid="proof-compare-new"] [data-testid="proof-markdown"] tbody tr',
  );
  await expect(added).toHaveCount(newRows);
  await expect(added.last()).toContainText('worker');
});

test('contract: the copied screenshot holds the markdown', async ({ relaunch, uiServer }) => {
  test.setTimeout(180_000);
  const { window: page } = await open(relaunch, uiServer.url);
  await tab(page, 1).click();
  await expect(diagram(page).locator('svg')).toBeVisible();
  await installClipboardSpy(page, { image: true });
  const button = page.locator('[data-testid="proof-shot-more"]');
  await button.hover();
  await button.click();
  await page.locator('[data-testid="proof-shot-copy"]').click();
  await expect
    .poll(
      () =>
        page.evaluate(
          () => (window as unknown as { __clipboardImages: Blob[] }).__clipboardImages.length,
        ),
      { timeout: CAPTURE_MS },
    )
    .toBe(1);
  const bytes = await page.evaluate(async () => {
    const blob = (window as unknown as { __clipboardImages: Blob[] }).__clipboardImages[0];
    const buf = new Uint8Array((await blob?.arrayBuffer()) ?? new ArrayBuffer(0));
    return btoa(String.fromCharCode(...buf.slice(0, 44)));
  });
  expect(pngHeight(bytes)).toBeGreaterThan(100);
});

test('a malformed markdown payload shows the load-failed state', async ({ relaunch, uiServer }) => {
  const { window: page } = await relaunch({
    control: markdownControl([], { 1: { data: { text: 5 } } }),
    timezoneId: 'UTC',
  });
  await openProofWindow(page, uiServer.url);
  await expect(page.getByText('Couldn’t load').first()).toBeVisible();
  await expect(markdown(page)).toHaveCount(0);
});
