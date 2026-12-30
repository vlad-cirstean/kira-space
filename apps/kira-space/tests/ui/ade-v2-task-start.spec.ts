import { expect, test } from './fixtures';
import {
  adeBoard,
  adeFixture,
  adeCard as card,
  expectAgentLaunched,
  expectLaunchRefused,
  openPlan,
  selectTask,
} from './support/adeV2';
import { t } from './support/capture';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';

// Start on the task detail's action bar (beside Archive), never the card: the orchestrator
// starts with no branch or worktree. Contract ade-start-task. Backend half: adeflow
// TestStartTaskNoBranch, TestStartTaskRepoless, TestStartTaskWorktree, TestStartTaskTakeOver,
// TestHostStartTaskNoBranch.

const start = t('ade-orchestrator-start');

const launch = {
  ...contract<Record<string, unknown>>('ade-start-task', 'AdeTaskService.StartTask'),
  ...adeFixture<Record<string, unknown>>('launch'),
};

/** The fixture board plus the flow test's fresh task: one unnamed row, orchestrator off. */
function freshBoard(state = 'off') {
  const fresh = contract<{
    task: Record<string, unknown>;
    branches: { setup: null }[];
  }>('ade-start-task', 'Board#fresh');
  return adeBoard((b) => {
    const task = {
      ...fresh.task,
      id: 'T_fresh',
      branchIds: ['b_fresh'],
      createdAt: 1_789_808_400_000,
      orchestrator: { state, waiting: 0 },
    };
    const row = {
      ...fresh.branches[0],
      id: 'b_fresh',
      taskId: 'T_fresh',
      codeRepoId: 'repo-api',
      addedAt: 1_789_808_400_000,
    };
    b.tasks.push(task as (typeof b.tasks)[number]);
    b.branches.push(row);
    const plan = b.plan as { day: Record<string, string>; order: string[] };
    plan.day.T_fresh = '2026-09-22';
    plan.order.unshift('T_fresh');
  });
}

/** A fresh task whose StartTask launches a task-level session (no branch). */
function startedMocks() {
  const fx = adeFixture<{ sessions: { id: string }[] }>('sessions');
  const base = fx.sessions.find((x) => x.id === launch.sessionId);
  return [
    { channel: IPC.adeTaskBoard, response: freshBoard() },
    { channel: IPC.adeTaskStartTask, response: launch },
    {
      channel: IPC.adeTaskSessions,
      response: { sessions: [{ ...base, taskId: 'T_fresh', branchId: '' }] },
    },
  ];
}

test('a fresh task shows Start in the panel action bar, not the card; the sessions plus offers an agent on the new branch', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: freshBoard() },
  ]);
  await expect(page.locator(card('T_fresh'))).toBeVisible();
  await expect(page.locator(`${card('T_fresh')} ${start}`)).toHaveCount(0);
  await selectTask(page, 'T_fresh');
  await expect(page.locator(`${t('ade-panel')} ${start}`)).toBeEnabled();
  const plus = page.locator(`${t('ade-session-bar-row')} ${t('ade-task-launch')}`);
  await expect(plus).toBeEnabled();
  await plus.click();
  await expect(
    page.locator('[data-testid^="menu-item-ade-task-launch-agent-"]').first(),
  ).not.toHaveAttribute('data-disabled', '');
  await expect(
    page.locator('[data-testid^="menu-item-ade-task-launch-terminal-"]').first(),
  ).toHaveAttribute('data-disabled', '');
});

test('Start sits before Archive, Files and the more menu in the action bar', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: freshBoard() },
  ]);
  await selectTask(page, 'T_fresh');
  const xs: number[] = [];
  for (const sel of [start, t('ade-panel-archive'), t('ade-panel-files'), t('ade-panel-more')]) {
    const box = await page.locator(`${t('ade-panel')} ${sel}`).boundingBox();
    expect(box).not.toBeNull();
    xs.push(box?.x ?? 0);
  }
  expect(xs).toEqual([...xs].sort((x, y) => x - y));
});

test('the header Start calls StartTask once and opens the agent in the sessions tab', async ({
  relaunch,
}) => {
  const { window: page, control } = await openPlan(relaunch, startedMocks());
  await selectTask(page, 'T_fresh');
  await page.locator(`${t('ade-panel')} ${start}`).click();
  await expect.poll(() => calls(control, IPC.adeTaskStartTask)).toHaveLength(1);
  const sent = calls(control, IPC.adeTaskStartTask)[0]?.args as Record<string, unknown>;
  expect(sent).toEqual({ taskId: 'T_fresh', provider: '' });
  expect(Object.keys(sent).sort()).toEqual(
    Object.keys(
      contract<Record<string, unknown>>('ade-start-task', 'args:AdeTaskService.StartTask'),
    ).sort(),
  );
  await expectAgentLaunched(page, control, launch.command);
  await expect(page.locator(t('repo-terminal-host')).getByRole('textbox')).toBeFocused();
  expect(calls(control, IPC.adeTaskStartAdHoc)).toHaveLength(0);
});

test('Start shows in the panel while the orchestrator is off, never for a running orchestrator', async ({
  relaunch,
}) => {
  const fx = adeFixture<{ sessions: Record<string, unknown>[] }>('sessions');
  const ended = { ...fx.sessions[0], taskId: 'T_fresh', branchId: '', state: 'stopped' };
  // Running is what the backend derives the state from; a stopped session leaves it off.
  for (const [state, sessions, shown] of [
    ['off', [], 1],
    ['off', [ended], 1],
    ['live', [], 0],
    ['busy', [], 0],
  ] as const) {
    const { window: page } = await openPlan(relaunch, [
      { channel: IPC.adeTaskBoard, response: freshBoard(state) },
      { channel: IPC.adeTaskSessions, response: { sessions } },
    ]);
    await selectTask(page, 'T_fresh');
    await expect(page.locator(t('ade-panel'))).toBeVisible();
    await expect(page.locator(`${t('ade-panel')} ${start}`)).toHaveCount(shown);
    await expect(page.locator(`${card('T_fresh')} ${start}`)).toHaveCount(0);
  }
  const { window: page } = await openPlan(relaunch);
  await expect(page.locator(card('R_sara'))).toBeVisible();
  await selectTask(page, 'R_sara');
  await expect(page.locator(`${t('ade-panel')} ${start}`)).toHaveCount(1);
});

test('a refusal lands in the panel action error and a toast; no terminal opens', async ({
  relaunch,
}) => {
  const refusal = JSON.parse(
    contract<string>('ade-start-task', 'error:AdeTaskService.StartTask#running'),
  ) as { code: string; message: string };
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: freshBoard() },
    { channel: IPC.adeTaskStartTask, error: refusal },
  ]);
  await selectTask(page, 'T_fresh');
  await page.locator(`${t('ade-panel')} ${start}`).click();
  await expect.poll(() => calls(control, IPC.adeTaskStartTask)).toHaveLength(1);
  const text = 'the orchestrator is already running; open it';
  await expectLaunchRefused(page, control, text);
});
