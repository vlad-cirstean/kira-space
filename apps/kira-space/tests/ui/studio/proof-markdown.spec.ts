import type { ControlSnapshot } from '../../ipc/support/types';
import { codicon, expect, part, scroll, studioTest as test, type UiPage } from '../fixtures';
import { IPC } from '../support/ipcChannels';
import {
  MARKDOWN_KEYS,
  markdownControl,
  markdownEditedSession,
  markdownStep,
  markdownText,
  markdownViewStates,
  openProofWindow,
  proofBoot,
  SESSION_ID,
} from './support/proof';

// biome-ignore lint/suspicious/noExplicitAny: logged bridge args
type Json = Record<string, any>;

const TITLES = ['#1 Errors by service', '#2 Share of 5xx', '#3 Checkout flow', '#4 Pay call'];
const tab = (page: UiPage, n: number) =>
  page.locator('[data-testid="tab"]', { hasText: TITLES[n - 1] });
const markdown = (page: UiPage) => page.locator('[data-testid="proof-markdown"]');
const diagram = (page: UiPage) => markdown(page).locator('[data-testid="proof-diagram"]');
const stepReady = (page: UiPage) =>
  expect(page.locator('[data-testid="proof-step"][data-ready="true"]').first()).toBeVisible();
const viewStateCalls = (log: { channel: string; args: unknown }[]) =>
  log.filter((c) => c.channel === IPC.proofSetViewState).map((c) => c.args as Json);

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
  ) => Promise<{ window: UiPage; control: { log(): { channel: string; args: unknown }[] } }>,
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
  const icons = page.locator(
    `[data-testid="proof-tabs"] [data-testid="tab"] ${codicon('markdown')}`,
  );
  await expect(icons).toHaveCount(4);

  await tab(page, 1).click();
  const rows = tableRows(markdownText('table-bar'));
  const body = markdown(page).getByRole('table');
  await expect(body.getByRole('columnheader')).toHaveText(rows[0] as string[]);
  const cells = body.getByRole('row').filter({ has: page.getByRole('cell') });
  await expect(cells).toHaveCount(rows.length - 1);
  for (const [i, row] of rows.slice(1).entries()) {
    await expect(cells.nth(i).getByRole('cell')).toHaveText(row);
  }
  await expect(diagram(page)).toHaveAttribute('data-diagram-type', 'xychart-beta');
  await expect(diagram(page).locator(`${part('diagram-svg')}`)).toBeVisible();
  await expect(diagram(page).locator(`${part('diagram-bar')}`)).toHaveCount(rows.length - 1);
  await stepReady(page);
});

test('contract: the pie draws one slice per entry', async ({ relaunch, uiServer }) => {
  const { window: page } = await open(relaunch, uiServer.url);
  await tab(page, 2).click();
  await expect(diagram(page)).toHaveAttribute('data-diagram-type', 'pie');
  const slices = markdownText('pie')
    .split('\n')
    .filter((l) => /^\s+"/.test(l)).length;
  await expect(diagram(page).locator(`${part('diagram-slice')}`)).toHaveCount(slices);
  await expect(markdown(page)).toContainText('Share by endpoint.');
  await stepReady(page);
});

test('contract: flowchart and sequence steps draw', async ({ relaunch, uiServer }) => {
  const { window: page } = await open(relaunch, uiServer.url);
  await tab(page, 3).click();
  await expect(diagram(page)).toHaveAttribute('data-diagram-type', 'flowchart');
  await expect(
    diagram(page)
      .locator(`${part('diagram-label')}`, { hasText: 'Checkout' })
      .first(),
  ).toBeVisible();
  await stepReady(page);

  await tab(page, 4).click();
  await expect(diagram(page)).toHaveAttribute('data-diagram-type', 'sequenceDiagram');
  await expect(
    diagram(page)
      .locator(`${part('diagram-label')}`, { hasText: 'API' })
      .first(),
  ).toBeVisible();
  await stepReady(page);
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
  await expect(markdown(page).locator(`${part('rich-bold')}, ${part('rich-image')}`)).toHaveCount(
    0,
  );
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
  await scroll(markdown(page)).to({ top: 300 });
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
    .poll(() =>
      scroll(markdown(reloaded))
        .read()
        .then((s) => s.top),
    )
    .toBe(saved?.resultScrollTop);
});

test('contract: an agent edit shows as the current revision with the new table row', async ({
  relaunch,
  uiServer,
}) => {
  const edited = markdownEditedSession();
  const rev = edited.current.rev as number;
  const { window: page } = await relaunch({
    control: [
      ...proofBoot(),
      { channel: IPC.proofSession, response: edited },
      ...MARKDOWN_KEYS.map((key, i) =>
        markdownStep(SESSION_ID, rev, i + 1, i === 0 ? 'table-bar-new' : key),
      ),
    ],
    timezoneId: 'UTC',
  });
  await openProofWindow(page, uiServer.url);
  await stepReady(page);

  await expect(page.locator('[data-testid="proof-change"]')).toHaveCount(0);
  await expect(page.locator('[data-testid="proof-view-compare"]')).toHaveCount(0);
  await tab(page, 1).click();
  const rows = tableRows(markdownText('table-bar-new')).length - 1;
  const shown = markdown(page)
    .getByRole('row')
    .filter({ has: page.getByRole('cell') });
  await expect(shown).toHaveCount(rows);
  await expect(shown.last()).toContainText('worker');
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
