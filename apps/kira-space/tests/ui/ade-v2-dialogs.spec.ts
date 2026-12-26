import { liveItem, pushApprovals } from '@workbench/testing/ui/approvals';
import { otherDriver } from '@workbench/testing/ui/driver/web';
import { expect, test, type UiPage } from './fixtures';
import {
  adeBoard,
  emitAgentEvent,
  emitAgentSessions,
  openBranchRow,
  openPlan,
  revealRow,
} from './support/adeV2';
import { dbQueryItem } from './support/approvalItems';
import { t } from './support/capture';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';

// Rebase, queue after, merge: the Claude dialog, its blocks, delivery and what is recorded.

const row = (id: string) => `[data-testid="ade-branch-row"][data-branch-id="${id}"]`;

async function openCard(page: UiPage, taskId: string): Promise<void> {
  await page
    .locator(`[data-testid="ade-card"][data-task-id="${taskId}"] [data-testid="ade-card-head"]`)
    .click();
  await expect(page.locator(t('ade-panel'))).toBeVisible();
}

test('Rebase on ↓N main shows the server prompt and starts a background run', async ({
  relaunch,
}) => {
  const { window: page, control } = await openPlan(relaunch);
  await revealRow(page, 'b_auth', 'board', 'ade-rebase');
  await page
    .locator(t('ade-task'), { has: page.locator(row('b_auth')) })
    .locator(t('ade-rebase'))
    .first()
    .click();
  const dialog = page.locator(t('ade-dialog'));
  await expect(dialog).toBeVisible();
  await expect(page.locator(t('ade-dialog-title'))).toHaveText('Rebase onto main');
  await expect(page.locator(t('ade-dialog-message'))).toHaveValue(
    'Rebase feat/billing onto origin/main.',
  );
  await expect(page.locator(t('ade-dialog-target'))).toHaveCount(0);
  await expect(page.locator(t('ade-dialog-send'))).toHaveText('Ask the orchestrator');
  // Mod+Enter is the GPUI dialog's own; the web one has no chord.
  if (otherDriver(page)) await page.keyboard.press('Control+Enter');
  else await page.locator(t('ade-dialog-send')).click();
  await expect(dialog).toBeHidden();
  const sent = calls(control, IPC.adeTaskAskOrchestrator);
  expect(sent).toHaveLength(1);
  expect(sent[0]?.args).toMatchObject({ branchId: 'b_auth', message: '', onto: null });
  expect(calls(control, IPC.adeTaskSend)).toHaveLength(0);
});

test('a blank message disables Send', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await revealRow(page, 'b_auth', 'board', 'ade-rebase');
  await page
    .locator(t('ade-task'), { has: page.locator(row('b_auth')) })
    .locator(t('ade-rebase'))
    .first()
    .click();
  await page.locator(t('ade-dialog-message')).fill('   ');
  await expect(page.locator(t('ade-dialog-send'))).toBeDisabled();
  await page.locator(t('ade-dialog-reset')).click();
  await expect(page.locator(t('ade-dialog-send'))).toBeEnabled();
});

test('queue after a review branch sends Rebase with queueWith', async ({ relaunch }) => {
  const board = adeBoard((bd) => {
    (bd.pairs as unknown[]).push({
      a: 'b_authui',
      b: 'b_sara',
      shared: ['src/payments/client.ts'],
      conflicts: ['src/payments/client.ts'],
    });
  });
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: board },
  ]);
  const branch = await openBranchRow(page, 'T_auth', 'b_authui');
  await branch.locator(t('ade-queue-after')).click();
  await page.locator(t('ade-dialog-send')).click();
  await expect.poll(() => calls(control, IPC.adeTaskAskOrchestrator)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskAskOrchestrator)[0]?.args).toMatchObject({
    queueWith: 'b_sara',
  });
  expect(calls(control, IPC.adeTaskSetQueuedAfter)).toHaveLength(0);
});

test('a TUI session at work lists a busy block with an override', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await emitAgentSessions(page, ['term-tk01']);
  await emitAgentEvent(page, 'term-tk01', 'UserPromptSubmit');
  await page.locator(row('b_billdash')).click({ button: 'right' });
  await page.getByRole('menuitem', { name: /Merge into develop/ }).click();
  await expect(page.locator(t('ade-dialog'))).toBeVisible();
});

// What the Go registry renders for `ade.merge.prompt`; the backend half checks the same prompt
// (adeflow TestGitExecMerge).
const MERGE_PROMPT = [
  'Merge feat/auth into develop (repo web).',
  '1. git fetch origin',
  '2. Use the develop worktree (git worktree list), else git worktree add <task worktree folder>/<name> develop and git worktree remove it when done.',
].join('\n');
const mergePreview = {
  channel: IPC.llmPromptsPreview,
  response: { errors: [], parts: [{ text: MERGE_PROMPT, var: '', value: '' }] },
};
const mergeCalls = (control: Parameters<typeof calls>[0]) =>
  calls(control, IPC.llmPromptsPreview).filter(
    (c) => (c.args as { id?: string } | undefined)?.id === 'ade.merge.prompt',
  );

test('a merge the agent finished is recorded, and a refusal is told', async ({ relaunch }) => {
  // One short line: the outcome is under test, not the prompt.
  const prompt = 'Merge it.';
  const { window: page, control } = await openPlan(relaunch, [
    {
      channel: IPC.llmPromptsPreview,
      response: { errors: [], parts: [{ text: prompt, var: '', value: '' }] },
    },
    {
      channel: IPC.adeTaskRecordMerge,
      error: { code: 'E_NOT_MERGED', message: 'feat/auth is not in develop yet' },
    },
  ]);
  await page.locator(row('b_authui')).click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Merge into develop' }).click();
  await expect(page.locator(t('ade-dialog-message'))).toHaveValue(prompt);
  await page
    .locator(t('ade-dialog-target-0'))
    .getByRole('button')
    .filter({ hasText: 'new session' })
    .click();
  await page.locator(t('ade-dialog-send')).click();
  await expect.poll(() => calls(control, IPC.adeTaskStartBranch)).toHaveLength(1);
  // The turn watch arms on the start reply; the dialog closes after it.
  await expect(page.locator(t('ade-dialog'))).toBeHidden();
  await emitAgentSessions(page, ['term-tk01']);
  await emitAgentEvent(page, 'term-tk01', 'Stop');
  await expect.poll(() => calls(control, IPC.adeTaskRecordMerge)).toHaveLength(1);
  await expect(page.getByText('feat/auth is not in develop yet')).toBeVisible();
  await expect.poll(() => calls(control, IPC.adeTaskEndMerge)).toHaveLength(1);
});

test('Merge from the fix menu: Go prompt, grant, recorded only after a Stop', async ({
  relaunch,
}) => {
  const { window: page, control } = await openPlan(relaunch, [mergePreview]);
  await page.locator(row('b_authui')).click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Merge into develop' }).click();
  await expect(page.locator(t('ade-dialog-title'))).toHaveText('Merge into develop');
  const message = page.locator(t('ade-dialog-message'));
  await expect(message).toHaveValue(MERGE_PROMPT);
  await expect
    .poll(() => mergeCalls(control).at(-1)?.args)
    .toMatchObject({
      id: 'ade.merge.prompt',
      vars: { target: 'develop', push: false },
    });
  await expect(page.locator(t('ade-dialog-push-label'))).toHaveText('Also push develop');
  await page.locator(t('ade-dialog-push')).click();
  await expect
    .poll(() => mergeCalls(control).at(-1)?.args)
    .toMatchObject({
      vars: { target: 'develop', push: true },
    });
  const target = page.locator(t('ade-dialog-target-0'));
  await expect(target).toHaveAttribute('data-slot', 'secondary-tabs');
  const newSession = target.getByRole('button').filter({ hasText: 'new session' });
  await newSession.click();
  await expect(newSession).toHaveAttribute('aria-pressed', 'true');
  await page.locator(t('ade-dialog-send')).click();
  await expect.poll(() => calls(control, IPC.adeTaskStartBranch)).toHaveLength(1);
  // The turn watch arms on the start reply; the dialog closes after it.
  await expect(page.locator(t('ade-dialog'))).toBeHidden();
  expect(calls(control, IPC.adeTaskBeginMerge)[0]?.args).toEqual({
    branchId: 'b_authui',
    target: 'develop',
    push: true,
  });
  expect(calls(control, IPC.adeTaskStartBranch)[0]?.args).toMatchObject({ message: MERGE_PROMPT });
  expect(calls(control, IPC.adeTaskRecordMerge)).toHaveLength(0);
  await emitAgentSessions(page, ['term-tk01']);
  await emitAgentEvent(page, 'term-tk01', 'Stop');
  await expect.poll(() => calls(control, IPC.adeTaskRecordMerge)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskRecordMerge)[0]?.args).toEqual({
    branchId: 'b_authui',
    target: 'develop',
  });
  await expect.poll(() => calls(control, IPC.adeTaskEndMerge)).toHaveLength(1);
});

test('a session that ends first records nothing and says so', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, [mergePreview]);
  await page.locator(row('b_authui')).click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Merge into develop' }).click();
  await page
    .locator(t('ade-dialog-target-0'))
    .getByRole('button')
    .filter({ hasText: 'new session' })
    .click();
  await page.locator(t('ade-dialog-send')).click();
  await expect.poll(() => calls(control, IPC.adeTaskStartBranch)).toHaveLength(1);
  // The turn watch arms on the start reply; the dialog closes after it.
  await expect(page.locator(t('ade-dialog'))).toBeHidden();
  await openCard(page, 'T_auth');
  await emitAgentEvent(page, 'term-tk01', 'SessionEnd');
  await expect(page.locator(t('ade-panel-action-error'))).toContainText(
    'The session ended before the merge finished; nothing recorded.',
  );
  expect(calls(control, IPC.adeTaskRecordMerge)).toHaveLength(0);
  await expect.poll(() => calls(control, IPC.adeTaskEndMerge)).toHaveLength(1);
});

test('the stale tip invites a right click and the fix menu re-merges', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  // reka tooltips open on pointermove; a pointer already resting on the target dispatches none.
  await page.mouse.move(0, 0);
  await page.locator(row('b_auth')).getByText('dev ⚠').hover();
  await expect(page.getByText('Right-click to re-merge.').first()).toBeVisible();
  await page.locator(row('b_auth')).click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Re-merge into develop (stale)' }).click();
  await expect(page.locator(t('ade-dialog-title'))).toHaveText('Re-merge into develop');
});

test('the fix menu offers Nothing to fix on a clean merged branch', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await page.locator(row('b_cart')).click({ button: 'right' });
  await expect(page.getByRole('menuitem', { name: 'Nothing to fix' })).toBeDisabled();
});

test('the fix menu lists re-merge, rebase onto main and force push', async ({ relaunch }) => {
  const board = adeBoard((b) => {
    (b.plan as { unpushed: Record<string, boolean> }).unpushed = { b_auth: true };
  });
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: board },
  ]);
  await page.locator(row('b_auth')).click({ button: 'right' });
  for (const name of ['Re-merge into develop (stale)', 'Rebase onto main', 'Force push']) {
    await expect(page.getByRole('menuitem', { name })).toBeVisible();
  }
  await page.keyboard.press('Escape');
  await openCard(page, 'T_auth');
});

async function openRebase(page: UiPage): Promise<void> {
  await revealRow(page, 'b_auth', 'board', 'ade-rebase');
  await page
    .locator(t('ade-task'), { has: page.locator(row('b_auth')) })
    .locator(t('ade-rebase'))
    .first()
    .click();
}

test('Escape on a typed message asks before discarding it', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await openRebase(page);
  await page.locator(t('ade-dialog-message')).fill('Keep me');
  await page.keyboard.press('Escape');
  await expect(page.locator(t('confirm-dialog'))).toBeVisible();
  // Escape answers the question above, not the dialog under it.
  await page.keyboard.press('Escape');
  await expect(page.locator(t('confirm-dialog'))).toHaveCount(0);
  await expect(page.locator(t('ade-dialog-message'))).toHaveValue('Keep me');
  await page.keyboard.press('Escape');
  await page.locator(t('confirm-dialog-confirm')).click();
  await expect(page.locator(t('ade-dialog'))).toHaveCount(0);
});

test('an approval over the dialog takes Escape and leaves it open', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await openRebase(page);
  await expect(page.locator(t('ade-dialog'))).toBeVisible();
  await pushApprovals(page, [liveItem(dbQueryItem('db.query:wide', 1))]);
  await expect(page.locator(t('approvals-dialog'))).toBeVisible();
  await page.keyboard.press('Shift+Escape');
  await expect(page.locator(t('approvals-dialog'))).toHaveCount(0);
  await expect(page.locator(t('ade-dialog'))).toBeVisible();
});

const atRisk = (branchId: string) => ({
  branchId,
  worktree: `~/kira-space-wts/web-app/${branchId}`,
  dirty: [{ code: 'M', path: 'src/a.ts' }],
  unmerged: 1,
  blocked: '',
  dirtyToken: `tok-${branchId}`,
});

async function openArchiveFromCard(page: UiPage): Promise<void> {
  await page
    .locator(`[data-testid="ade-card"][data-task-id="T_auth"] [data-testid="ade-card-head"]`)
    .click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Archive' }).click();
}

test('a refused Delete anyway is told after its dialog closed', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    {
      channel: IPC.adeTaskArchiveRisk,
      response: { taskId: 'T_auth', branches: [atRisk('b_auth')] },
    },
    {
      channel: IPC.adeTaskArchiveTask,
      error: { code: 'E_CHANGED', message: 'the worktree changed since it was read' },
    },
  ]);
  await openArchiveFromCard(page);
  await page.locator(t('ade-dialog-delete')).click();
  await expect(page.locator(t('ade-dialog'))).toHaveCount(0);
  await expect(page.getByText('the worktree changed since it was read').first()).toBeVisible();
});

test('a partly sent archive stops instead of sending the first branch again', async ({
  relaunch,
}) => {
  const message = 'Save it.';
  const { window: page, control } = await openPlan(relaunch, [
    {
      channel: IPC.adeTaskArchiveRisk,
      response: { taskId: 'T_auth', branches: [atRisk('b_auth'), atRisk('b_authui')] },
    },
    {
      channel: IPC.adeTaskStartBranch,
      args: { branchId: 'b_authui', message },
      error: { code: 'E_PREPARING', message: 'setup still runs' },
    },
  ]);
  await openArchiveFromCard(page);
  await page.locator(t('ade-dialog-message')).fill(message);
  await page.locator(t('ade-dialog-send')).click();
  await expect(page.locator(t('ade-dialog'))).toHaveCount(0);
  await expect(page.getByText('setup still runs')).toBeVisible();
  // Longer than the retry after a running setup.
  await new Promise((done) => setTimeout(done, 2500));
  // b_auth has a running session; b_authui needs a new one.
  expect(calls(control, IPC.adeTaskSend)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskStartBranch)).toHaveLength(1);
});
