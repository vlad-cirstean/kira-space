import type { ApprovalItem } from '@shared/domain/approvals';
import { liveItem, pushApprovals } from '@workbench/testing/ui/approvals';
import { expect, test, webEval } from './fixtures';
import { editorText } from './studio/support/editorText';
import { dbQueryItem, responseReview } from './support/approvalItems';
import { contract } from './support/contract';

// Frontend half of adeflow TestOrchestratorSpawn and dbmcpflow TestDbMcpExplainApproval: Go
// payloads never render a blank card.

const t = (id: string) => `[data-testid="${id}"]`;

function first(scenario: string, key: string): ApprovalItem {
  const [it] = contract<ApprovalItem[]>(scenario, key);
  if (!it) throw new Error(`contract ${scenario} has no item`);
  return liveItem(it);
}

test('contract: a task.create repo without a base shows its brief and Approve', async ({
  relaunch,
}) => {
  const it = first('ade-orchestrator', 'ApprovalsService.List#taskCreateNoBase');
  const { window: page } = await relaunch({});
  await pushApprovals(page, [it]);
  const card = page.locator(t(`approval-item-${it.id}`));
  await expect(card.locator(t('ade-task-create-brief'))).toContainText('never made');
  await expect(page.locator(t(`approval-approve-${it.id}`))).toBeVisible();
  await expect(card.locator(t('approval-unreadable'))).toHaveCount(0);
});

test('contract: an explain approval is labelled Explain and shows the agent SQL', async ({
  relaunch,
}) => {
  const it = first('dbmcp-explain-approval', 'ApprovalsService.List');
  const sql = (it.payload as { statement: string }).statement;
  const { window: page } = await relaunch({});
  await pushApprovals(page, [it]);
  const card = page.locator(t(`approval-item-${it.id}`));
  await expect(card.locator(t('approval-operation'))).toHaveText('Explain');
  await expect(card.locator(t('db-mcp-approval-body'))).toBeVisible();
  const squash = (x: string) => x.replace(/\s+/g, ' ').trim();
  await expect
    .poll(async () => squash(await editorText(page.locator(t('db-mcp-approval-statement')))))
    .toBe(squash(sql));
  await expect(page.locator(t(`approval-approve-${it.id}`))).toBeVisible();
});

test('a payload the kind cannot read shows an error and Deny, never a blank card', async ({
  relaunch,
}) => {
  const good = first('ade-orchestrator', 'ApprovalsService.List#taskCreateNoBase');
  const it = { ...good, payload: { nonsense: true } };
  const { window: page } = await relaunch({});
  await pushApprovals(page, [it]);
  const card = page.locator(t(`approval-item-${it.id}`));
  await expect(card.locator(t('approval-unreadable'))).toBeVisible();
  await expect(page.locator(t(`approval-deny-${it.id}`))).toBeVisible();
  await expect(page.locator(t(`approval-approve-${it.id}`))).toHaveCount(0);
});

// Monaco and its worker cost tens of MB: only kinds that render in it may load it.
const monacoLoaded = (page: import('@workbench/testing/ui/driver/api').UiPage) =>
  webEval(page, () => 'MonacoEnvironment' in self);

test('an ADE approval does not load Monaco', { tag: '@web' }, async ({ relaunch }) => {
  const it = first('ade-orchestrator', 'ApprovalsService.List#taskCreateNoBase');
  const { window: page } = await relaunch({});
  await pushApprovals(page, [it]);
  await expect(page.locator(t(`approval-item-${it.id}`))).toBeVisible();
  expect(await monacoLoaded(page)).toBe(false);
});

test('a db.query approval loads Monaco', { tag: '@web' }, async ({ relaunch }) => {
  const it = dbQueryItem('db.query:1', 3);
  const { window: page } = await relaunch({});
  await pushApprovals(page, [it]);
  await expect(page.locator(t(`approval-item-${it.id}`))).toBeVisible();
  await expect.poll(() => monacoLoaded(page)).toBe(true);
});

test('the response table columns resize by key, between their bounds', async ({ relaunch }) => {
  const { item, control } = responseReview();
  const { window: page } = await relaunch({ control });
  await pushApprovals(page, [item]);
  const handle = page.locator('[data-testid="db-mcp-preview-column-resize"]').first();
  await expect(handle).toBeVisible();
  const read = async (name: string): Promise<number> => Number(await handle.getAttribute(name));
  const [start, min, max] = [
    await read('aria-valuenow'),
    await read('aria-valuemin'),
    await read('aria-valuemax'),
  ];

  await handle.focus();
  await page.keyboard.press('ArrowRight');
  await expect.poll(() => read('aria-valuenow')).toBeGreaterThan(start);
  await page.keyboard.press('Home');
  await expect.poll(() => read('aria-valuenow')).toBe(min);
  await page.keyboard.press('End');
  await expect.poll(() => read('aria-valuenow')).toBe(max);
});
