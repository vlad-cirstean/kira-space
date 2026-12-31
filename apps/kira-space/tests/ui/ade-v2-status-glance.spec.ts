import type { ApprovalItem } from '@shared/domain/approvals';
import { expect, test, type UiPage } from './fixtures';
import {
  type AdeBoardFx,
  adeBoard,
  adeFixture,
  emitSessions,
  openBranchTip,
  openPlan,
  openTask,
} from './support/adeV2';
import { t } from './support/capture';
import { contract } from './support/contract';
import { IPC } from './support/ipcChannels';
import { emitEvent } from './support/mockRuntime';

// Status at a glance: no chip for any fact, the branch diffstat, and the sessions indicator asking
// for the user while a request waits in the approval queue. Contract ade-status-glance; backend
// half: flows/adeflow statusglance_test.go (TestStatusGlanceEndedDirty) and flows/dbmcpflow
// e2e_approvals_sessions_test.go (an item names the session that asks).

const SCENARIO = 'ade-status-glance';
const TASK = 'T_cart';
const ROW = 'b_cart';
const card = (id: string) => `${t('ade-card')}[data-task-id="${id}"]`;
const cell = (page: UiPage, id: string) => page.locator(`${card(id)} ${t('ade-status-cell')}`);
const glyph = (page: UiPage, id: string) => page.locator(`${card(id)} ${t('ade-card-sessions')}`);

interface BranchFx extends Record<string, unknown> {
  dirty: unknown[];
  diffStat: { files: number; added: number; deleted: number };
}
interface WireSession extends Record<string, unknown> {
  id: string;
}

const [ended] = contract<BranchFx[]>(SCENARIO, 'AdeTaskService.Board#ended-dirty');

function boardEnded(edit?: (b: AdeBoardFx) => void): AdeBoardFx {
  if (!ended) throw new Error('contract has no row');
  return adeBoard((b) => {
    const row = b.branches.find((x) => x.id === ROW);
    if (!row) throw new Error(`${ROW} missing`);
    Object.assign(row, { dirty: ended.dirty, diffStat: ended.diffStat });
    edit?.(b);
  });
}

// The ended session of the contract on the fixture's stopped session of the branch.
function sessionsWith(patch: Partial<WireSession>): { sessions: WireSession[] } {
  const base = adeFixture<{ sessions: WireSession[] }>('sessions');
  const ended = contract<{ sessions: WireSession[] }>(
    SCENARIO,
    'AdeTaskService.Sessions#ended-dirty',
  ).sessions[0];
  return {
    sessions: base.sessions.map((s) =>
      s.branchId === ROW ? { ...s, state: ended?.state, ...patch } : s,
    ),
  };
}

/** A queued request as the orchestrator flow records it, asked by `session` on `task`. */
function held(session: string, taskId: string): ApprovalItem {
  const [item] = contract<ApprovalItem[]>('ade-orchestrator', 'ApprovalsService.List#taskCreate');
  if (!item) throw new Error('contract has no approval');
  return { ...item, origin: { ...item.origin, session, taskId } };
}

test('contract: a dirty, finished or waiting task raises no chip, only its step', async ({
  relaunch,
}) => {
  const step = 'Reconciling the cart totals';
  const { window: page } = await openPlan(relaunch, [
    {
      channel: IPC.adeTaskBoard,
      response: boardEnded((b) => {
        const task = b.tasks.find((x) => x.id === TASK);
        if (task) Object.assign(task, { step });
      }),
    },
    { channel: IPC.adeTaskSessions, response: sessionsWith({ unseen: true }) },
  ]);
  await expect(cell(page, TASK).locator(t('ade-task-step'))).toHaveText(step);
  await expect(cell(page, TASK).locator(t('ade-task-status'))).toHaveCount(0);
  const tip = await openBranchTip(page, TASK, ROW);
  await expect(tip.locator(t('ade-branch-tip-changes'))).toHaveText('2 files, +3 −1');
  await openTask(page, TASK);
  await expect(page.locator(`${t('ade-panel')} ${t('ade-task-status')}`)).toHaveCount(0);
});

test('contract: a held request lights the asking session and its task until answered', async ({
  relaunch,
}) => {
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.approvalsList, response: [held('h001', 'T_hooks')] },
  ]);
  await expect(glyph(page, 'T_hooks')).toHaveAttribute('data-sessions', 'input');
  await expect(page.locator(t('status-agents'))).toHaveAccessibleName(/1 needs input/);
  control.respond(IPC.approvalsList, []);
  await emitEvent(page, IPC.approvalsChanged, []);
  await expect(glyph(page, 'T_hooks')).not.toHaveAttribute('data-sessions', 'input');
  await expect(page.locator(t('status-agents'))).not.toHaveAccessibleName(/input/);
});

test('contract: a held request with no session lights its task', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.approvalsList, response: [held('', 'T_push')] },
    { channel: IPC.adeTaskSessions, response: { sessions: [] } },
  ]);
  await expect(glyph(page, 'T_push')).toHaveAttribute('data-sessions', 'input');
  await expect(glyph(page, 'T_hooks')).not.toHaveAttribute('data-sessions', 'input');
  await expect(page.locator(t('status-agents'))).toHaveAccessibleName(/1 needs input/);
});

test('sessions that change keep the card free of chips', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: adeBoard(() => {}) },
    { channel: IPC.adeTaskSessions, response: sessionsWith({ unseen: true }) },
  ]);
  await expect(glyph(page, TASK)).toHaveAttribute('data-sessions', 'unseen');
  control.respond(IPC.adeTaskSessions, sessionsWith({ unseen: false }));
  await emitSessions(page);
  await expect(glyph(page, TASK)).not.toHaveAttribute('data-sessions', 'unseen');
  await expect(cell(page, TASK).locator(t('ade-task-status'))).toHaveCount(0);
});
