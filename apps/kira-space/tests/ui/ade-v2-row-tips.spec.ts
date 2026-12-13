import type { Locator, Page } from '@playwright/test';
import { expect, test } from './fixtures';
import { adeBoard, emitAgentEvent, emitAgentSessions, openPlan, revealRow } from './support/adeV2';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';

// Task list tooltips: title above hint, one tooltip for a step's facts, a click hint on buttons.
// Presentation only, so no flow test: no IPC call or result changes.

const t = (id: string) => `[data-testid="${id}"]`;
const card = (id: string) => `${t('ade-card')}[data-task-id="${id}"]`;
const tip = (page: Page) => page.locator(t('tooltip-details')).first();

async function stacked(details: Locator): Promise<void> {
  const title = details.locator(t('tooltip-details-title'));
  const hint = details.locator(t('tooltip-details-hint'));
  await expect(title).toBeVisible();
  await expect(hint).toBeVisible();
  const [tb, hb] = [await title.boundingBox(), await hint.boundingBox()];
  expect(hb?.y ?? 0).toBeGreaterThanOrEqual((tb?.y ?? 0) + (tb?.height ?? 0));
}

test('action tooltips stack title above hint', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await revealRow(page, 'b_deps', 'board', 'ade-branch-review');
  const btn = page.locator(
    `${t('ade-branch-row')}[data-branch-id="b_deps"] ${t('ade-branch-review')}`,
  );
  await btn.hover();
  const details = tip(page);
  await expect(details.locator(t('tooltip-details-title'))).toHaveText(
    (await btn.getAttribute('aria-label')) ?? '',
  );
  await stacked(details);
});

test('sessions indicator says what a click does', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  const btn = page.locator(`${card('T_deps')} ${t('ade-card-sessions')}`);
  await expect(btn).toHaveAttribute('data-state', 'input');
  await btn.hover();
  await expect(tip(page).locator(t('tooltip-details-title'))).toHaveText('Agent needs your input');
  await expect(tip(page).locator(t('tooltip-details-hint'))).toHaveText(
    'Click to open the session and answer',
  );

  await page.mouse.move(0, 0);
  await expect(tip(page)).toBeHidden();
  await btn.focus();
  await expect(tip(page).locator(t('tooltip-details-hint'))).toHaveText(
    'Click to open the session and answer',
  );
});

test('task tag explains itself', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  const tag = page.locator(`${card('T_cart')} ${t('ade-tag')}[data-kind="blocked"]`);
  await tag.hover();
  await expect(tip(page).locator(t('tooltip-details-title'))).toHaveText('Blocked');
  await expect(tip(page).locator(t('tooltip-details-hint'))).toHaveText(
    'A run or worktree setup failed or is stuck',
  );
});

test('branch tip groups facts in rows', async ({ relaunch }) => {
  const board = adeBoard((b) => {
    const row = b.branches.find((x) => x.id === 'b_auth');
    if (!row) throw new Error('fixture branch missing');
    row.worktree = '';
    row.detached = {
      head: '',
      worktree: '/tmp/wt/auth',
      holder: { kind: 'none', taskId: '', branchId: '', worktree: '' },
    };
  });
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: board },
  ]);
  await page
    .locator(`${t('ade-branch-row')}[data-branch-id="b_auth"] ${t('ade-branch-name')}`)
    .first()
    .hover();
  const branchTip = page.locator(t('ade-branch-tip')).first();
  await expect(branchTip.locator(t('ade-chip')).first()).toBeVisible();
  await expect(branchTip).toContainText('Merged into');
  await expect(branchTip).toContainText('Worktree');
  await expect(branchTip).toContainText('Branch checked out elsewhere');

  await page.mouse.move(0, 0);
  await page
    .locator(
      `${t('ade-branch-row')}[data-branch-id="b_li"] ${t('ade-branch-name')}, ${t('ade-branch-row')}[data-branch-id="b_sara"] ${t('ade-branch-name')}`,
    )
    .first()
    .hover();
  await expect(branchTip).toContainText('Owner');
  // Reka repeats the content in a hidden role=tooltip copy; count the visible one only.
  await expect(
    branchTip.locator(':scope > :not([role="tooltip"])').getByText('Someone else’s branch'),
  ).toHaveCount(1);
});

test('attention tip names the kind, wait and action', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await emitAgentSessions(page, ['term-9ab0']);
  await emitAgentEvent(page, 'term-9ab0', 'Notification');
  await page
    .locator(`${t('ade-branch-row')}[data-branch-id="b_auth"] ${t('ade-attention')}`)
    .hover();
  const details = tip(page);
  await expect(details.locator(t('tooltip-details-title'))).toHaveText('Question');
  await expect(details.locator('[data-label="Waiting since"]')).toBeVisible();
  await expect(details.locator('[data-label="On click"]')).toBeVisible();
});

test("a waiting session's ! opens it", async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch);
  await emitAgentSessions(page, ['term-9ab0']);
  await emitAgentEvent(page, 'term-9ab0', 'Notification');
  await page
    .locator(`${t('ade-branch-row')}[data-branch-id="b_auth"] ${t('ade-attention')}`)
    .click();
  await expect.poll(() => calls(control, IPC.adeTaskFocusSession)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskFocusSession)[0]?.args).toMatchObject({
    sessionId: '9ab0',
    taskId: 'T_auth',
  });
});
