import type { ApprovalItem } from '@shared/domain/approvals';
import { answeredOk, liveItem, pushApprovals } from '@workbench/testing/ui/approvals';
import type { ContractJson } from '@workbench/testing/ui/contract';
import { expect, test, type UiPage } from './fixtures';
import { adeBoard, adeFixture, FIXED_NOW, openPlan, openTask } from './support/adeV2';
import { seedApprovals } from './support/approvals';
import { t } from './support/capture';
import { contract } from './support/contract';
import { armFirstFrame, firstFrame, framesLate } from './support/firstFrame';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';
import type { ControlSnapshot } from './support/types';

// Contract ade-orchestrator; backend half: flows/adeflow TestOrchestrator (orchestrator_test.go).

const ORCH = 'T_orch';
const CHILD = 'T_child';

type Json = ContractJson;

interface BoardFx {
  tasks: Json[];
  repos: Json[];
  [key: string]: unknown;
}

/** The contract board with real ids: both tasks on the fixture day, no branches. */
function orchestratorBoard(edit: (orch: Json, child: Json) => void = () => {}) {
  const fx = contract<BoardFx>('ade-orchestrator', 'AdeTaskService.Board#orchestrator');
  const base = adeFixture<BoardFx>('board');
  return adeBoard((board) => {
    const [orch, child] = fx.tasks as [Json, Json];
    orch.id = ORCH;
    child.id = CHILD;
    child.parentId = ORCH;
    for (const task of [orch, child]) {
      task.createdAt = FIXED_NOW - 864e5;
      task.branchIds = [];
    }
    edit(orch, child);
    board.tasks = [orch, child] as typeof board.tasks;
    board.repos = base.repos;
    board.branches = [];
    board.plan = {
      backlog: [],
      day: { [ORCH]: '2026-09-22', [CHILD]: '2026-09-22' },
      order: [ORCH, CHILD],
      orderRev: '',
      queuedAfter: {},
      unpushed: {},
    };
  });
}

const boardSnapshot = (board = orchestratorBoard()): ControlSnapshot => ({
  channel: IPC.adeTaskBoard,
  response: board,
});

async function openActivity(page: UiPage, taskId: string): Promise<void> {
  await openTask(page, taskId);
  await page.locator(t('ade-panel-tab-activity')).click();
  await expect(page.locator(t('ade-task-chain'))).toBeVisible();
}

function taskCreateItem(): ApprovalItem {
  const [it] = contract<ApprovalItem[]>('ade-orchestrator', 'ApprovalsService.List#taskCreate');
  if (!it) throw new Error('contract has no item');
  return liveItem(it, 1800, FIXED_NOW);
}

test('task.create approval shows title, parent, workflow, repos and brief', async ({
  relaunch,
}) => {
  const it = taskCreateItem();
  const { window: page, control } = await openPlan(relaunch, [
    ...seedApprovals([it]),
    { channel: IPC.approvalsAnswer, response: answeredOk([it.id]) },
  ]);
  const dialog = page.locator(t('approvals-dialog'));
  await expect(dialog).toBeVisible();
  await dialog.locator(t('approval-details-toggle')).click();
  await expect(dialog.locator(t('approval-origin'))).toContainText('Ship login');
  await expect(dialog.locator(t('approval-target-name'))).toHaveText('API login');
  const body = dialog.locator(t(`approval-item-${it.id}`));
  await expect(body.locator(t('ade-task-create-workflow'))).toContainText('flow');
  const repo = body.locator(t('ade-task-create-repo'));
  await expect(repo).toHaveCount(1);
  await expect(repo).toContainText('api');
  await expect(body.locator(t('ade-task-create-base'))).toContainText('main');
  await expect(body.locator(t('ade-task-create-brief'))).toContainText(
    'Wire the login form to the API.',
  );
  await expect(body.locator(t('ade-task-create-brief'))).toContainText(
    'Hand back the endpoint list.',
  );
  await dialog.locator(t(`approval-approve-${it.id}`)).click();
  await expect.poll(() => calls(control, IPC.approvalsAnswer)).toHaveLength(1);
  expect(calls(control, IPC.approvalsAnswer)[0]?.args).toMatchObject({
    ids: [it.id],
    approve: true,
  });
});

test('task.create brief is in the dialog first frame', async ({ relaunch }) => {
  const it = taskCreateItem();
  const { window: page } = await openPlan(relaunch, []);
  await armFirstFrame(page, 'approvals-dialog', 'ade-task-create-brief');
  await pushApprovals(page, [it]);
  const frame = await firstFrame(page);
  expect(framesLate(frame)).toBe(0);
  expect(frame.textAtDialogFrame).toContain('Wire the login form to the API.');
});

test('orchestrator card groups children and child links to parent', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [boardSnapshot()]);
  const orch = page.locator(`${t('ade-card')}[data-task-id="${ORCH}"]`);
  await expect(orch.locator(t('ade-orchestrator-badge'))).toBeVisible();
  const children = orch.locator(t('ade-card-children'));
  await expect(children).toBeVisible();
  const row = children.locator(`${t('ade-card-child')}[data-task-id="${CHILD}"]`);
  await expect(row).toContainText('API login');
  await expect(children.locator(t('ade-card-child'))).toHaveCount(1);

  const child = page.locator(`${t('ade-card')}[data-task-id="${CHILD}"]`);
  const chip = child.locator(t('ade-parent-chip'));
  await expect(chip).toContainText('Ship login');
  await chip.click();
  await expect(orch).toHaveAttribute('aria-current', 'true');

  await row.click();
  await expect(child).toHaveAttribute('aria-current', 'true');
  await expect(page.locator(t('ade-task-parent-row'))).toContainText('Ship login');

  await chip.click();
  await expect(orch).toHaveAttribute('aria-current', 'true');
  await row.press('Enter');
  await expect(child).toHaveAttribute('aria-current', 'true');
});

test('the parent chip opens the parent by keyboard', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [boardSnapshot()]);
  const orch = page.locator(`${t('ade-card')}[data-task-id="${ORCH}"]`);
  const chip = page.locator(`${t('ade-card')}[data-task-id="${CHILD}"] ${t('ade-parent-chip')}`);
  await chip.press('Enter');
  await expect(orch).toHaveAttribute('aria-current', 'true');
});

test('a done orchestrator shows Done', async ({ relaunch }) => {
  const board = orchestratorBoard((orch) => {
    orch.done = true;
  });
  const { window: page } = await openPlan(relaunch, [boardSnapshot(board)]);
  const orch = page.locator(`${t('ade-card')}[data-task-id="${ORCH}"]`);
  await expect(orch.locator(`${t('ade-tag')}[data-kind="done"]`)).toHaveAccessibleName('Done');
  await expect(orch.locator(`${t('ade-card-child')}[data-finished]`)).toHaveCount(0);
});

test('parent chain renders child handover with link', async ({ relaunch }) => {
  const fx = contract<{ handovers: Json[] }>('ade-orchestrator', 'AdeTaskService.Handovers#parent');
  const handovers = fx.handovers.map((h, i) => ({
    ...h,
    id: `h_${i}`,
    taskId: ORCH,
    ...(h.source === 'child' ? { fromTaskId: CHILD } : {}),
  }));
  const { window: page } = await openPlan(relaunch, [
    boardSnapshot(),
    { channel: IPC.adeTaskHandovers, response: { handovers } },
  ]);
  await openActivity(page, ORCH);
  const rows = page.locator(`${t('ade-task-chain')} ${t('ade-note-row')}[data-source="child"]`);
  await expect(rows).toHaveCount(2);
  await expect(rows.locator(t('ade-handover-edit'))).toHaveCount(0);
  await expect(rows.locator(t('ade-handover-child-empty'))).toHaveCount(2);
  await expect(rows.locator(t('ade-handover-child-empty')).first()).toContainText(
    'Finished without a handover',
  );
  const link = rows.locator(t('ade-handover-child-link'));
  await expect(link.first()).toBeVisible();
  await link.first().click();
  await expect(page.locator(`${t('ade-card')}[data-task-id="${CHILD}"]`)).toHaveAttribute(
    'aria-current',
    'true',
  );
});

test('add popover has no kind choice and creates a plain task', async ({ relaunch }) => {
  const created = { ...adeFixture<Json>('task'), id: ORCH };
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskCreateTask, response: created },
  ]);
  await page.locator(t('ade-add')).click();
  await page.locator(t('ade-nw-title')).fill('Ship login');
  await expect(page.locator(t('ade-nw-kind'))).toHaveCount(0);
  await page.locator(t('ade-nw-add')).click();
  await expect.poll(() => calls(control, IPC.adeTaskCreateTask)).toHaveLength(1);
  const args = calls(control, IPC.adeTaskCreateTask)[0]?.args as Json;
  expect(args).toMatchObject({ title: 'Ship login' });
  expect(args).not.toHaveProperty('kind');
});
