import type { ConnectionSummary } from '@shared/domain/connection';
import type { PromptKind } from '@shared/domain/prompts';
import { emitPrompts, routed } from '@workbench/testing/ui/prompts';
import { expect, studioTest as test } from '../fixtures';
import { contract } from '../support/contract';
import { IPC } from '../support/ipcChannels';
import { lastEdits, type Relaunch } from './support/connectionForm';
import { openSettings } from './support/settings';
import { connectionRow } from './support/tree';

// A connection the upgrade closed to agents: the notice, the dialog tabs and the settings list.
// Backend half: dbflow TestConnectionHeldWithoutMasking, contract connection-mcp-held.
// `@desktop`: the web UI has no held notice.

const KEY = 'connection-mcp-held';
const dlg = '[data-testid="connection-file-dialog"]';
const notice = '[data-testid="mcp-held-dialog"]';

const held = () => contract<ConnectionSummary[]>(KEY, 'ConnectionsService.List');
const notices = () =>
  contract<{ kind: PromptKind; ref: string; title: string }[]>(KEY, 'PromptsService.List');

interface Case {
  kind?: string;
  queries?: boolean;
}

/** The recorded redis connection, or that record as a sqlite one held for queries. */
function setup({ kind = 'redis', queries = false }: Case = {}) {
  const record = held()[0];
  if (!record) throw new Error('contract has no held connection');
  const conn = queries
    ? { ...record, kind, mcpHeld: false, mcpQueriesHeld: true, mcpEnabled: true }
    : record;
  const modes = queries ? { read: 'deny', write: 'deny', ddl: 'deny' } : {};
  const value = {
    name: conn.name,
    kind: conn.kind,
    mcp: { enabled: true, ...modes },
    masks: [{ column: 'email', kind: 'email' }],
  };
  const text = `name: ${conn.name}\nkind: ${conn.kind}\n`;
  const detail = {
    ...contract<object>('connection-form', 'file#read'),
    file: conn.file,
    id: conn.id,
    text,
  };
  return {
    conn,
    control: [
      { channel: IPC.connectionsList, response: [conn] },
      {
        channel: IPC.connectionConfigView,
        response: contract<object>('connection-files', 'ConnectionConfigService.View'),
      },
      { channel: IPC.connectionConfigFile, response: detail },
      { channel: IPC.connectionConfigForm, response: { problem: null, text, value } },
      { channel: IPC.connectionsDismissMcpNotice, response: null },
    ],
  };
}

async function openTab(relaunch: Relaunch, tab: 'mcp' | 'privacy', c: Case = {}) {
  const { conn, control: snapshots } = setup(c);
  const { window: page, control } = await relaunch({ control: snapshots });
  await (await connectionRow(page, conn.name)).click({ button: 'right' });
  await page.click('[data-testid="menu-item-edit"]');
  await expect(page.locator(dlg)).toBeVisible();
  await page.locator(`[data-testid="connection-tab-${tab}"]`).click();
  return { page, control };
}

async function showNotice(relaunch: Relaunch, c: Case = {}) {
  const { conn, control: snapshots } = setup(c);
  const { window: page, control } = await relaunch({ control: snapshots });
  const title = notices()[0]?.title ?? '';
  await emitPrompts(page, [routed('mcp-held', conn.id, { title })]);
  await expect(page.locator(notice)).toBeVisible();
  return { page, control, conn };
}

test('contract: the notice says masking is gone; Keep off dismisses it', {
  tag: '@desktop',
}, async ({ relaunch }) => {
  const { page, control } = await showNotice(relaunch);
  await expect(page.locator(notice)).toContainText('which has no masking now');
  await expect(page.locator('[data-testid="mcp-held-body"]')).toContainText(
    'Masking is no longer available',
  );
  await page.click('[data-testid="mcp-held-keep-off"]');
  await expect
    .poll(() => control.log().find((e) => e.channel === IPC.connectionsDismissMcpNotice)?.args)
    .toEqual(contract<object>(KEY, 'args:ConnectionsService.DismissMcpNotice'));
  await expect(page.locator(notice)).toHaveCount(0);
});

test('a failed Keep off shows its error and keeps the notice open', { tag: '@desktop' }, async ({
  relaunch,
}) => {
  const { conn, control } = setup({ kind: 'sqlite', queries: true });
  const failure = { code: 'E_CONFLICT', message: 'local.yaml cannot be written.' };
  const snapshots = control.map((s) =>
    s.channel === IPC.connectionsDismissMcpNotice ? { channel: s.channel, error: failure } : s,
  );
  const { window: page } = await relaunch({ control: snapshots });
  await emitPrompts(page, [routed('mcp-held', conn.id, { title: 'Held' })]);
  await page.click('[data-testid="mcp-held-keep-off"]');
  await expect(page.locator('[data-testid="mcp-held-error"]')).toContainText(failure.message);
  await expect(page.locator(notice)).toBeVisible();
});

test('a held query mode gets its own words; Open connection opens the MCP tab', {
  tag: '@desktop',
}, async ({ relaunch }) => {
  const { page } = await showNotice(relaunch, { kind: 'sqlite', queries: true });
  await expect(page.locator('[data-testid="mcp-held-body"]')).toContainText(
    'apply to browsing only',
  );
  await page.click('[data-testid="mcp-held-open"]');
  await expect(page.locator(dlg)).toBeVisible();
  await expect(page.locator('[data-testid="connection-mcp-queries-held"]')).toBeVisible();
});

test('the MCP tab says why MCP is off', { tag: '@desktop' }, async ({ relaunch }) => {
  const { page } = await openTab(relaunch, 'mcp');
  await expect(page.locator('[data-testid="connection-mcp-held"]')).toContainText(
    'has no masking now',
  );
});

test('the leftover rules are read only; Remove all leaves MCP off', { tag: '@desktop' }, async ({
  relaunch,
}) => {
  const { page, control } = await openTab(relaunch, 'privacy');
  await expect(page.locator('[data-testid="connection-mcp-held"]')).toBeVisible();
  await expect(page.locator('[data-testid="mask-rule"]')).toHaveCount(1);
  await expect(page.locator('[data-testid="mask-rule-add"]')).toHaveCount(0);
  await expect(page.locator('[data-testid="mask-rule-remove"]')).toHaveCount(0);
  await expect(page.locator('[data-testid="connection-privacy-overview"]')).toHaveCount(0);
  await page.click('[data-testid="mask-rule-remove-all"]');
  await expect(page.locator('[data-testid="mask-rule"]')).toHaveCount(0);
  await expect.poll(() => lastEdits(control)).toContain('masks=unset');
  await expect.poll(() => lastEdits(control)).toContain('mcp.enabled=unset');
});

test('a connection held for queries says so on both tabs', { tag: '@desktop' }, async ({
  relaunch,
}) => {
  const { page } = await openTab(relaunch, 'privacy', { kind: 'sqlite', queries: true });
  await expect(page.locator('[data-testid="connection-mcp-queries-held"]')).toBeVisible();
  await page.locator('[data-testid="connection-tab-mcp"]').click();
  await expect(page.locator('[data-testid="connection-mcp-queries-held"]')).toBeVisible();
});

test('a held file that still shows its old modes gets the held note', { tag: '@desktop' }, async ({
  relaunch,
}) => {
  const { conn, control } = setup({ kind: 'sqlite', queries: true });
  // The store says deny; a file Kira could not write still says allow.
  const value = {
    name: conn.name,
    kind: 'sqlite',
    mcp: { enabled: true, read: 'allow' },
    masks: [{ column: 'email', kind: 'email' }],
  };
  const snapshots = control.map((s) =>
    s.channel === IPC.connectionConfigForm
      ? { ...s, response: { problem: null, text: `name: ${conn.name}\nkind: sqlite\n`, value } }
      : s,
  );
  const { window: page } = await relaunch({ control: snapshots });
  await (await connectionRow(page, conn.name)).click({ button: 'right' });
  await page.click('[data-testid="menu-item-edit"]');
  await page.locator('[data-testid="connection-tab-mcp"]').click();
  await expect(page.locator('[data-testid="connection-mcp-queries-held"]')).toBeVisible();
  await expect(page.locator('[data-testid="connection-mcp-unrestricted"]')).toHaveCount(0);
});

test('the settings list marks the held connection', { tag: '@desktop' }, async ({ relaunch }) => {
  const { conn, control } = setup();
  const { window: page } = await relaunch({ control });
  await openSettings(page);
  await page.click('[data-testid="settings-section-Studio MCP connections"]');
  await expect(page.locator(`[data-testid="db-mcp-connection-held-${conn.id}"]`)).toContainText(
    'mask rules on a type without masking',
  );
});

test('a restricted connection with a query mode on says queries are not limited', {
  tag: '@desktop',
}, async ({ relaunch }) => {
  const { conn, control } = setup({ kind: 'sqlite', queries: true });
  const open = { ...conn, mcpQueriesHeld: false };
  const value = {
    name: conn.name,
    kind: 'sqlite',
    mcp: { enabled: true },
    masks: [{ column: 'email', kind: 'email' }],
  };
  const snapshots = control.map((s) => {
    if (s.channel === IPC.connectionsList) return { ...s, response: [open] };
    if (s.channel !== IPC.connectionConfigForm) return s;
    const text = `name: ${conn.name}\nkind: sqlite\n`;
    return { ...s, response: { problem: null, text, value } };
  });
  const { window: page } = await relaunch({
    control: [
      ...snapshots,
      { channel: IPC.maskReviewPending, response: { count: 0 } },
      {
        channel: IPC.maskReviewColumns,
        response: contract<object>('privacy-masking', 'MaskRulesService.ReviewColumns'),
      },
    ],
  });
  await (await connectionRow(page, conn.name)).click({ button: 'right' });
  await page.click('[data-testid="menu-item-edit"]');
  const note = page.locator('[data-testid="connection-mcp-unrestricted"]');
  for (const tab of ['mcp', 'privacy']) {
    await page.locator(`[data-testid="connection-tab-${tab}"]`).click();
    await expect(note).toContainText('apply to browsing only');
  }
});
