import { expect } from '@workbench/testing/ui/driver/expect';
import { test } from './fixtures';
import {
  adeFixture,
  emitAgentEvent,
  emitAgentSessions,
  openBranchRow,
  openPlan,
} from './support/adeV2';
import { t } from './support/capture';
import { contract } from './support/contract';
import { IPC } from './support/ipcChannels';

// A session on one row shows its glyph on that row of the task's Main tab; a click opens it in
// the Sessions tab. Contract ade-branch-sessions; backend half: flows/adeflow sessions_test.go
// (TestBranchSessions).

const SCENARIO = 'ade-branch-sessions';
const TASK = 'T_bill';
const WITH = 'b_billdash';
const WITHOUT = 'b_bill';
const SESSION = 'bs01';

const { sessions: wire } = contract<{ sessions: Record<string, unknown>[] }>(
  SCENARIO,
  'AdeTaskService.Sessions',
);

async function open(relaunch: Parameters<typeof openPlan>[0]) {
  const fx = adeFixture<{ sessions: { taskId: string }[] }>('sessions');
  const live = wire[0];
  if (!live) throw new Error('contract has no session');
  const sessions = [
    ...fx.sessions.filter((s) => s.taskId !== TASK),
    { ...live, id: SESSION, taskId: TASK, branchId: WITH, terminalId: `term-${SESSION}` },
  ];
  const app = await openPlan(relaunch, [{ channel: IPC.adeTaskSessions, response: { sessions } }]);
  await emitAgentSessions(app.window, [`term-${SESSION}`]);
  await emitAgentEvent(app.window, `term-${SESSION}`, 'UserPromptSubmit');
  return app;
}

test('contract: the row holding a session shows its glyph, the other row none', async ({
  relaunch,
}) => {
  const { window: page } = await open(relaunch);
  const withRow = await openBranchRow(page, TASK, WITH);
  await expect(withRow.locator(t('ade-branch-sessions'))).toHaveAttribute('data-state', 'running');
  const withoutRow = page.locator(`${t('ade-task-branch')}[data-branch-id="${WITHOUT}"]`);
  await expect(withoutRow).toBeVisible();
  await expect(withoutRow.locator(t('ade-branch-sessions'))).toHaveCount(0);
});

test('contract: the glyph opens that session in the Sessions tab', async ({ relaunch }) => {
  const { window: page } = await open(relaunch);
  const row = await openBranchRow(page, TASK, WITH);
  await row.locator(t('ade-branch-sessions')).click();
  await expect(page.locator(t('ade-sessions-tab'))).toBeVisible();
  await expect(page.locator(t(`ade-session-tab-${SESSION}`))).toHaveAttribute(
    'data-selected',
    'true',
  );
});

test('the glyph tooltip says it opens the session, not the task list', async ({ relaunch }) => {
  const { window: page } = await open(relaunch);
  const row = await openBranchRow(page, TASK, WITH);
  await row.locator(t('ade-branch-sessions')).hover();
  const tip = page.locator('[data-slot="tooltip-content"]');
  await expect(tip).toContainText('Click to open this session');
  await expect(tip).not.toContainText('see this task');
});

test('a board branch row opens its task on the Main tab, with no branch view', async ({
  relaunch,
}) => {
  const { window: page } = await open(relaunch);
  await page
    .locator(`${t('ade-branch-row')}[data-branch-id="${WITH}"]`)
    .first()
    .click();
  await expect(page.locator(t('ade-main-tab'))).toBeVisible();
  await expect(page.locator(`${t('ade-task-branch')}[data-branch-id="${WITH}"]`)).toBeVisible();
  await expect(page.locator(t('ade-panel-back'))).toHaveCount(0);
});
