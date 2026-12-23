import type { UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import { test } from './fixtures';
import {
  adeFixture,
  adeHistory,
  archivedTaskFx,
  bandOf,
  FIXED_NOW,
  openPlan,
} from './support/adeV2';
import { t } from './support/capture';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';
import { emitWailsEvent } from './support/mockRuntime';

// Archived work stays viewable and read-only; Restore brings it back. Contract ade-archived;
// backend half adeflow TestArchivedTaskKeepsData.

function sessionsWith(branchId: string) {
  const fx = adeFixture<{ sessions: Record<string, unknown>[] }>('sessions');
  const stopped = {
    ...fx.sessions.find((s) => s.id === 'sp11'),
    id: 'h1s1',
    taskId: 'H_1',
    branchId,
  };
  return { channel: IPC.adeTaskSessions, response: { ...fx, sessions: [...fx.sessions, stopped] } };
}

async function pickArchived(page: UiPage, taskId: string): Promise<void> {
  await page.locator(t('ade-archived-find')).click();
  await page.locator(t(`ade-archived-find-option-${taskId}`)).click();
}

test('the archived finder lists archived tasks and filters them', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await expect(page.locator(t('ade-tab-archived'))).toHaveCount(0);
  await page.locator(t('ade-archived-find')).click();
  await expect(page.locator('[data-testid^="ade-archived-find-option-"]')).toHaveCount(5);
  const input = page.getByPlaceholder('Find archived task');
  await input.fill('login');
  await expect(page.locator('[data-testid^="ade-archived-find-option-"]')).toHaveCount(1);
  await expect(page.locator('[data-testid^="ade-archived-find-option-"]')).toContainText(
    'Fix login redirect loop',
  );
  await input.fill('zzz');
  await expect(page.locator(t('ade-archived-find-empty'))).toBeVisible();
});

test('the archived finder matches a task by its Jira key', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await page.locator(t('ade-archived-find')).click();
  await page.getByPlaceholder('Find archived task').fill('KIRA-77');
  await expect(page.locator('[data-testid^="ade-archived-find-option-"]')).toHaveCount(1);
  await expect(page.locator('[data-testid^="ade-archived-find-option-"]')).toContainText(
    'Fix login redirect loop',
  );
});

test('picking an old archived task reveals its day and opens its panel', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskArchivedTask, response: archivedTaskFx('H_5') },
  ]);
  await pickArchived(page, 'H_5');
  await expect(page.locator(`${t('ade-history-row')}[data-task-id="H_5"]`)).toBeVisible();
  await expect(page.locator(t('ade-panel-title'))).toBeVisible();
  await expect(page.locator(t('ade-history-bar'))).toBeVisible();
  await page.locator(t('ade-current-work')).click();
  await expect(page.locator(t('ade-history-bar'))).toHaveCount(0);
});

test('finding a task archived today opens History on Today', async ({ relaunch }) => {
  const history = adeHistory((h) => {
    const entry = h.history.find((e) => e.taskId === 'H_1');
    if (entry) entry.archivedAt = FIXED_NOW - 36e5;
  });
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskHistory, response: history },
    { channel: IPC.adeTaskArchivedTask, response: archivedTaskFx('H_1') },
  ]);
  await pickArchived(page, 'H_1');
  await expect(page.locator(t('ade-load-history'))).toContainText('Hide history');
  await expect(
    bandOf(page, 0).locator(`${t('ade-history-row')}[data-task-id="H_1"]`),
  ).toBeVisible();
  await expect(page.locator(t('ade-panel-title'))).toBeVisible();
});

test('an archived task opens on Activity, read-only', async ({ relaunch }) => {
  const fx = archivedTaskFx();
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskArchivedTask, response: fx },
    sessionsWith(fx.branches[0].id),
    {
      channel: IPC.adeTaskHandovers,
      response: {
        handovers: [
          {
            id: 'n1',
            taskId: 'H_1',
            fromStepId: '',
            fromStepName: '',
            toStepId: '',
            toStepName: '',
            body: fx.task.notes,
            source: 'user',
            state: 'note',
            finished: false,
            dismissed: false,
            edited: false,
            sessionId: '',
            createdAt: 1,
            updatedAt: 1,
          },
        ],
      },
    },
  ]);
  await pickArchived(page, 'H_1');
  await expect.poll(() => calls(control, IPC.adeTaskArchivedTask)).toHaveLength(1);
  const sent = calls(control, IPC.adeTaskArchivedTask)[0]?.args as Record<string, unknown>;
  expect(sent).toEqual({ taskId: 'H_1' });
  expect(Object.keys(sent)).toEqual(
    Object.keys(
      contract<Record<string, unknown>>('ade-archived', 'args:AdeTaskService.ArchivedTask'),
    ),
  );

  await expect(page.locator(t('ade-panel-title'))).toHaveText('Fix login');
  await expect(page.locator(t('ade-task-step'))).toHaveCount(0);
  await expect(page.locator(t('ade-panel-facts'))).not.toBeEmpty();
  await expect(page.locator(t('ade-panel-tab-main'))).toHaveCount(0);
  await expect(page.locator(t('ade-activity-tab'))).toBeVisible();
  const links = page.locator(`${t('ade-activity-tab')} ${t('ade-links-row')}`);
  await expect(links.filter({ hasText: 'KIRA-12' })).toHaveCount(1);
  await expect(links.filter({ hasText: 'api!9' })).toHaveCount(1);
  const body = page.locator(`${t('ade-activity-tab')} ${t('ade-handover-body')}`);
  await expect(body).toContainText('remember the cache');
  await expect(page.locator(`${t('ade-activity-tab')} [contenteditable]`)).toHaveCount(0);
  await expect(page.locator(t('ade-notes-toolbar-btn'))).toHaveCount(0);
  await expect(page.locator(t('ade-panel-files'))).toHaveCount(0);
  await expect(page.locator(t('ade-panel-more'))).toHaveCount(0);

  await page.locator(t('ade-panel-tab-sessions')).click();
  await expect(page.locator(t('ade-sessions-row')).first()).toContainText('feat/api-keep');
});

test('Restore sends the task id and opens it in the Plan', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch);
  await pickArchived(page, 'H_1');
  await page.locator(t('ade-archived-restore')).click();
  await expect.poll(() => calls(control, IPC.adeTaskRestoreTask)).toHaveLength(1);
  const sent = calls(control, IPC.adeTaskRestoreTask)[0]?.args as Record<string, unknown>;
  expect(sent).toEqual({ taskId: 'H_1' });
  expect(Object.keys(sent)).toEqual(
    Object.keys(
      contract<Record<string, unknown>>('ade-archived', 'args:AdeTaskService.RestoreTask'),
    ),
  );
  await expect(page.locator(t('ade-plan'))).toBeVisible();
  await expect(page.locator(t('ade-panel'))).toBeVisible();
});

test('a refused Restore shows the error and keeps the archived panel', async ({ relaunch }) => {
  const refusal = JSON.parse(
    contract<string>('ade-archived', 'error:AdeTaskService.RestoreTask#branch-live'),
  ) as { code: string; message: string };
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskRestoreTask, error: refusal },
  ]);
  await pickArchived(page, 'H_1');
  await page.locator(t('ade-archived-restore')).click();
  await expect(page.locator(t('ade-archived-restore-error'))).toContainText(
    'branch feat/api-keep is on task',
  );
  await expect(page.locator(t('ade-archived-restore'))).toBeVisible();
});

test('a Plan history item opens the same full panel beside the Plan', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await page.locator(t('ade-load-history')).click();
  await page.locator(t('ade-history-row')).first().click();
  await expect(page.locator(t('ade-plan'))).toBeVisible();
  await expect(page.locator(t('ade-panel-title'))).toHaveText('Fix login');
  await expect(page.locator(t('ade-archived-restore'))).toBeVisible();
  await expect(page.locator(t('ade-activity-tab'))).toBeVisible();
});

async function openArchivedSessions(page: UiPage): Promise<void> {
  await pickArchived(page, 'H_1');
  await page.locator(t('ade-panel-tab-sessions')).click();
}

test('Resume restores the task, then takes the session over', async ({ relaunch }) => {
  const fx = archivedTaskFx();
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskArchivedTask, response: fx },
    sessionsWith(fx.branches[0].id),
  ]);
  await openArchivedSessions(page);
  await expect(
    page.locator(t('ade-sessions-row-hint')).filter({ hasText: 'Take over' }),
  ).toHaveCount(0);
  await page.locator(t('ade-sessions-row')).first().click();
  await expect.poll(() => calls(control, IPC.adeTaskTakeOver)).toHaveLength(1);
  const restore = calls(control, IPC.adeTaskRestoreTask);
  expect(restore).toHaveLength(1);
  expect(restore[0]?.args).toEqual({ taskId: 'H_1' });
  const sent = calls(control, IPC.adeTaskTakeOver)[0]?.args as Record<string, unknown>;
  expect(sent).toEqual({ sessionId: 'h1s1', stopIfRunning: true });
  expect(Object.keys(sent)).toEqual(
    Object.keys(contract<Record<string, unknown>>('ade-archived', 'args:AdeTaskService.TakeOver')),
  );
});

test('a refused Resume shows the error and launches nothing', async ({ relaunch }) => {
  const refusal = JSON.parse(
    contract<string>('ade-archived', 'error:AdeTaskService.RestoreTask#branch-live'),
  ) as { code: string; message: string };
  const fx = archivedTaskFx();
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskArchivedTask, response: fx },
    sessionsWith(fx.branches[0].id),
    { channel: IPC.adeTaskRestoreTask, error: refusal },
  ]);
  await openArchivedSessions(page);
  await page.locator(t('ade-sessions-row')).first().click();
  await expect(page.locator(t('ade-panel-action-error'))).toContainText(
    'branch feat/api-keep is on task',
  );
  expect(calls(control, IPC.adeTaskTakeOver)).toHaveLength(0);
});

// Backend half adeflow TestArchivedTaskKeepsData: the archive's board push carries history: true.
test('archived history refetches only on a push that flags it', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch);
  await expect.poll(() => calls(control, IPC.adeTaskHistory)).toHaveLength(1);
  await emitWailsEvent(page, IPC.adeTaskBoardChanged, {
    refs: false,
    taskIds: ['T_cart'],
    history: false,
  });
  await expect.poll(() => calls(control, IPC.adeTaskBoard)).toHaveLength(2);
  expect(calls(control, IPC.adeTaskHistory)).toHaveLength(1);
  await emitWailsEvent(page, IPC.adeTaskBoardChanged, {
    refs: false,
    taskIds: ['H_1'],
    history: true,
  });
  await expect.poll(() => calls(control, IPC.adeTaskHistory)).toHaveLength(2);
});
