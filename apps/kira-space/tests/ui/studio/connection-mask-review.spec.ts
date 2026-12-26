import type { ConnectionSummary } from '@shared/domain/connection';
import type { ConnectionConfigView, ConnectionFileDetail } from '@shared/domain/connectionConfig';
import type { MaskReviewListing } from '@shared/domain/maskReview';
import { emitPrompts, routed } from '@workbench/testing/ui/prompts';
import { expect, studioTest as test } from '../fixtures';
import { contract } from '../support/contract';
import { IPC } from '../support/ipcChannels';
import { lastEdits } from './support/connectionForm';
import { connectionRow } from './support/tree';

// Column review in the connection Privacy tab and the masking prompt. Backend half: dbmcpflow
// TestDbMcpColumnReview.

const FILE = 'local.yaml';
const dlg = '[data-testid="connection-file-dialog"]';
const rows = '[data-testid="connection-privacy-review-row"]';

const list = () => contract<ConnectionSummary[]>('connection-files', 'ConnectionsService.List');
const view = () =>
  contract<ConnectionConfigView>('connection-files', 'ConnectionConfigService.View');
const listing = () =>
  contract<MaskReviewListing>('dbmcp-mask-review', 'MaskRulesService.ReviewColumns');

type Relaunch = Parameters<Parameters<typeof test>[2]>[0]['relaunch'];

interface Draft {
  kind?: string;
  reviewed?: string[];
  masks?: { table?: string; column: string; kind: string }[];
  offline?: boolean;
}

function control(d: Draft) {
  const kind = d.kind ?? 'sqlite';
  const lines = ['name: Local', `kind: ${kind}`, 'mcp:', '  enabled: true'];
  const value: Record<string, unknown> = { name: 'Local', kind, mcp: { enabled: true } };
  if (d.reviewed) {
    lines.push('mask_review:', '  columns:', ...d.reviewed.map((x) => `    - ${x}`));
    value.mask_review = { columns: d.reviewed };
  }
  if (d.masks) {
    lines.push('masks:', ...d.masks.map((m) => `  - column: ${m.column}\n    kind: ${m.kind}`));
    value.masks = d.masks;
  }
  const text = `${lines.join('\n')}\n`;
  const base = contract<ConnectionFileDetail>('connection-form', 'file#read');
  const detail = { ...base, file: FILE, id: list()[0]?.id ?? '', text };
  return [
    { channel: IPC.connectionsList, response: list() },
    { channel: IPC.connectionConfigView, response: view() },
    { channel: IPC.connectionConfigFile, response: detail },
    { channel: IPC.connectionConfigForm, response: { problem: null, text, value } },
    {
      channel: IPC.maskReviewColumns,
      response: d.offline ? { ...listing(), applicable: false, columns: [] } : listing(),
    },
    { channel: IPC.maskReviewPending, response: { count: 2 } },
  ];
}

async function open(relaunch: Relaunch, d: Draft = {}) {
  const { window: page, control: ipc } = await relaunch({ control: control(d) });
  await (await connectionRow(page, 'Local')).click({ button: 'right' });
  await page.click('[data-testid="menu-item-edit"]');
  await expect(page.locator(dlg)).toBeVisible();
  await page.locator('[data-testid="connection-tab-privacy"]').click();
  return { page, ipc };
}

const action = (page: Awaited<ReturnType<typeof open>>['page'], ref: string, id: string) =>
  page.locator(`${rows}[data-ref="${ref}"] [data-testid="connection-privacy-review-${id}"]`);

test('contract: rows show masked, reviewed and needs-review states from the draft', async ({
  relaunch,
}) => {
  const { page } = await open(relaunch, {
    reviewed: ['notes.id'],
    masks: [{ column: 'body', kind: 'redact' }],
  });
  const all = listing().columns;
  await page.locator('[data-testid="connection-privacy-review-filter-all"]').click();
  await expect(page.locator(rows)).toHaveCount(all.length);
  await expect(page.locator(`${rows}[data-ref="notes.id"]`)).toHaveAttribute(
    'data-review-state',
    'reviewed',
  );
  await expect(page.locator(`${rows}[data-ref="notes.body"]`)).toHaveAttribute(
    'data-review-state',
    'masked',
  );
  await expect(page.locator(`${rows}[data-ref="notes.secret"]`)).toHaveAttribute(
    'data-review-state',
    'pending',
  );
  await expect(action(page, 'notes.body', 'allow')).toHaveCount(0);
  await expect(action(page, 'notes.body', 'mask-as')).toHaveCount(0);
  await expect(action(page, 'notes.id', 'undo')).toBeVisible();
  await expect(page.locator(`${rows}[data-ref="notes.secret"]`)).toContainText('Hidden from agent');
  await expect(page.locator('[data-testid="connection-privacy-review-status"]')).toContainText(
    'hidden until you decide',
  );
});

test('the default filter shows what needs review; search narrows the list', async ({
  relaunch,
}) => {
  const { page } = await open(relaunch, { reviewed: ['notes.id'] });
  await expect(page.locator(rows)).toHaveCount(2);
  await page.locator('[data-testid="connection-privacy-review-filter-all"]').click();
  await page.locator('[data-testid="connection-privacy-review-search"]').fill('secret');
  await expect(page.locator(rows)).toHaveCount(1);
});

test('Allow reviews one column; Allow all waiting reviews the rest', async ({ relaunch }) => {
  const { page } = await open(relaunch, { reviewed: ['notes.id'] });
  await action(page, 'notes.body', 'allow').click();
  await expect(page.locator(rows)).toHaveCount(1);
  await page.locator('[data-testid="connection-privacy-review-allow-all"]').click();
  await expect(page.locator('[data-testid="connection-privacy-review-status"]')).toContainText(
    'Every column is masked or allowed',
  );
  await page.locator('[data-testid="connection-privacy-review-filter-all"]').click();
  await expect(page.locator(`${rows}[data-ref="notes.secret"]`)).toHaveAttribute(
    'data-review-state',
    'reviewed',
  );
});

test('turning the switch on records every live column as reviewed', async ({ relaunch }) => {
  const { page, ipc } = await open(relaunch);
  const on = page.locator('[data-testid="connection-privacy-review-on"]');
  await expect(on).toHaveAttribute('aria-checked', 'false');
  await expect(page.locator('[data-testid="connection-privacy-review-status"]')).toContainText(
    'Off',
  );
  await on.click();
  await expect(on).toHaveAttribute('aria-checked', 'true');
  const live = listing().columns.map((c) => c.ref);
  await expect.poll(() => lastEdits(ipc)).toContain(`mask_review.columns=${JSON.stringify(live)}`);
  await expect(page.locator('[data-testid="connection-privacy-review-status"]')).toContainText(
    'Every column is masked or allowed',
  );
});

test('turning the switch off asks first', async ({ relaunch }) => {
  const { page, ipc } = await open(relaunch, { reviewed: ['notes.id'] });
  const on = page.locator('[data-testid="connection-privacy-review-on"]');
  await on.click();
  await expect(page.locator('[data-testid="confirm-dialog"]')).toContainText('unmasked');
  await page.click('[data-testid="confirm-dialog-confirm"]');
  await expect(on).toHaveAttribute('aria-checked', 'false');
  await expect.poll(() => lastEdits(ipc)).toContain('mask_review=unset');
});

test('an unreachable server says to connect and keeps the saved entries', async ({ relaunch }) => {
  const { page } = await open(relaunch, { reviewed: ['notes.id'], offline: true });
  await expect(page.locator('[data-testid="connection-privacy-review-offline"]')).toBeVisible();
  await expect(page.locator(rows)).toHaveCount(0);
});

test('a kind without columns says review does not apply', async ({ relaunch }) => {
  const { page } = await open(relaunch, { kind: 'mongodb' });
  await expect(page.locator('[data-testid="connection-privacy-review-na"]')).toBeVisible();
  await expect(page.locator('[data-testid="connection-section-privacy"]')).toContainText(
    'dotted path',
  );
  await expect(page.locator('[data-testid="connection-privacy-review-on"]')).toHaveCount(0);
});

test('the masking prompt shows the count; Review masking opens the Privacy tab', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: control({ reviewed: ['notes.id'] }) });
  const id = list()[0]?.id ?? '';
  await emitPrompts(page, [
    routed('masking', id, { title: 'New columns on Local need a masking review' }),
  ]);
  const prompt = page.locator('[data-testid="masking-review-dialog"]');
  await expect(prompt).toContainText('2 new columns are withheld');
  await page.locator('[data-testid="masking-review-open"]').click();
  await expect(page.locator(dlg)).toBeVisible();
  await expect(page.locator('[data-testid="connection-section-privacy"]')).toBeVisible();
  await expect(page.locator('[data-testid="connection-privacy-review"]')).toBeVisible();
});
