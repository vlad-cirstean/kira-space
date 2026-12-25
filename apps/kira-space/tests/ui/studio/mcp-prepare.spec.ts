import type { PreparedItem } from '@shared/domain/prepared';
import { emitPrompts, routed } from '@workbench/testing/ui/prompts';
import { expect, settle, test } from '../fixtures';
import { contract } from '../support/contract';
import { IPC } from '../support/ipcChannels';
import type { ControlSnapshot } from '../support/types';
import { modeTab } from './support/apiMode';
import { installClipboardSpy, lastClipboardWrite } from './support/clipboard';
import { editorText } from './support/editorText';
import { postgresConnectionSummary } from './support/postgresFixture';

// The prepare tool's window half: each routed prepared prompt is taken once and opens, unrun, in
// its module. Backend half: dbmcpflow TestE2EPrepare, contract dbmcp-prepare.

const item = (kind: PreparedItem['kind']) =>
  contract<PreparedItem>('dbmcp-prepare', `PreparedService.Take#${kind}`);
const sql = item('sql');
const curl = item('curl');
const script = item('script');

const take = (ref: string, it: PreparedItem): ControlSnapshot => ({
  channel: IPC.preparedTake,
  args: { id: ref },
  response: it,
});

const CONTROL: ControlSnapshot[] = [
  {
    channel: IPC.connectionsList,
    response: [postgresConnectionSummary(sql.connectionId, 'Notes DB', 'green')],
  },
  { channel: IPC.terminalOpen, response: { shell: '/bin/zsh' } },
  take('p-sql', sql),
  take('p-curl', curl),
  take('p-script', script),
];

const tabs = (page: import('@workbench/testing/ui/driver/api').UiPage) =>
  page.locator('[data-testid="tab"]');

test('prepared sql opens unrun in a new console tab of its connection', async ({ relaunch }) => {
  const { window: page, control } = await relaunch({ control: CONTROL });
  await emitPrompts(page, [routed('prepared', 'p-sql')]);

  await expect(modeTab(page, 'studio')).toHaveAttribute('aria-pressed', 'true');
  const view = page.locator('[data-testid="console-view"]');
  await expect(view).toBeVisible();
  expect(await editorText(view)).toBe(sql.text);
  await expect(tabs(page)).toHaveCount(1);
  // Nothing connected or ran.
  const channels = control.log().map((e) => e.channel);
  expect(channels).not.toContain(IPC.connectionsConnect);
  expect(channels.filter((c) => c.toLowerCase().includes('execute'))).toEqual([]);
});

test('prepared curl opens in a new request tab, parsed and unsent', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: CONTROL });
  await emitPrompts(page, [routed('prepared', 'p-curl')]);

  // What the fixture curl says, each part checked against its text so the two cannot drift.
  const want = {
    method: 'POST',
    url: 'https://api.example.com/v1/items?limit=2',
    headers: [
      ['Content-Type', 'application/json'],
      ['X-Trace', 'abc'],
    ],
    body: '{"name":"widget","qty":3}',
  };
  for (const part of [want.url, want.body, ...want.headers.map((h) => h.join(': '))]) {
    expect(curl.text).toContain(part);
  }
  await expect(modeTab(page, 'api')).toHaveAttribute('aria-pressed', 'true');
  await expect(page.locator('[data-testid="http-method-chip"]')).toHaveText(want.method);
  await expect(page.locator('[data-testid="http-url"]')).toHaveValue(want.url);
  await page.click('[data-testid="http-request-pane-headers"]');
  const rows = page.locator('[data-testid="http-header-row"]');
  for (const [i, h] of want.headers.entries()) {
    await expect(rows.nth(i).locator('[data-testid="http-header-name"]')).toHaveValue(h[0] ?? '');
    await expect(rows.nth(i).locator('[data-testid="http-header-value"]')).toHaveValue(h[1] ?? '');
  }
  await page.click('[data-testid="http-request-pane-body"]');
  const pane = page.locator('[data-testid="http-request-pane"]');
  expect(await editorText(pane)).toBe(want.body);
});

test('prepared script opens in a new terminal tab, shown above it and never run', async ({
  relaunch,
}) => {
  const { window: page, control } = await relaunch({ control: CONTROL });
  await installClipboardSpy(page);
  await emitPrompts(page, [routed('prepared', 'p-script')]);

  await expect(modeTab(page, 'automations')).toHaveAttribute('aria-pressed', 'true');
  const bar = page.locator('[data-testid="prepared-script-bar"]');
  await expect(bar).toBeVisible();
  const shown = await page.locator('[data-testid="prepared-script-text"]').textContent();
  expect(shown).toBe(script.text);
  await expect(tabs(page)).toHaveCount(1);
  // A plain shell: the script text is never the command, and nothing is written to it.
  const opened = control.log().filter((e) => e.channel === IPC.terminalOpen);
  expect(opened).toHaveLength(1);
  expect((opened[0]?.args as { command?: string } | undefined)?.command).toBe('');
  expect(control.log().some((e) => e.channel === IPC.terminalWrite)).toBe(false);

  await page.click('[data-testid="prepared-script-copy"]');
  expect(await lastClipboardWrite(page)).toBe(script.text);
  // No bracketed paste in the mock shell, so Insert is off and copy is the way.
  await expect(page.locator('[data-testid="prepared-script-insert"]')).toBeDisabled();

  await page.click('[data-testid="prepared-script-dismiss"]');
  await expect(bar).toHaveCount(0);
});

test('a prompt for another window opens nothing and is never taken', async ({ relaunch }) => {
  const { window: page, control } = await relaunch({ control: CONTROL });
  await emitPrompts(page, [routed('prepared', 'p-sql', { target: 'other-window' })]);
  await settle(page, 'a second Prepare call, if one were coming, would arrive in this time', 500);
  expect(control.log().some((e) => e.channel === IPC.preparedTake)).toBe(false);
  await expect(tabs(page)).toHaveCount(0);
  await expect(page.locator('[data-testid="console-view"]')).toHaveCount(0);
});
