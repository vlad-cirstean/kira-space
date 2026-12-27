import { expect, test, type UiPage } from './fixtures';
import {
  type AdeBoardFx,
  adeBoard,
  adeFixture,
  emitAgentEvent,
  emitAgentSessions,
  emitSessions,
  openBranchTip,
  openPlan,
  openTask,
} from './support/adeV2';
import { t } from './support/capture';
import { contract } from './support/contract';
import { IPC } from './support/ipcChannels';

// Status at a glance: finished, uncommitted and idle waits, several chips, the branch diffstat.
// Contract ade-status-glance; backend half: flows/adeflow statusglance_test.go
// (TestStatusGlanceEndedDirty).

const SCENARIO = 'ade-status-glance';
const TASK = 'T_cart';
const ROW = 'b_cart';
const card = (id: string) => `${t('ade-card')}[data-task-id="${id}"]`;
const chips = (page: UiPage, id: string) => page.locator(`${card(id)} ${t('ade-status-cell')}`);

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

test('contract: a branch left dirty after its session ended waits as uncommitted work, with its diffstat', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: boardEnded() },
    { channel: IPC.adeTaskSessions, response: sessionsWith({}) },
  ]);
  await expect(chips(page, TASK).locator(t('ade-task-status'))).toHaveText('Uncommitted work');
  const tip = await openBranchTip(page, TASK, ROW);
  await expect(tip.locator(t('ade-branch-tip-changes'))).toHaveText('2 files, +3 −1');
});

test('without a session on the branch, dirty files raise no wait', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: boardEnded() },
    {
      channel: IPC.adeTaskSessions,
      response: {
        sessions: sessionsWith({}).sessions.filter((s) => s.branchId !== ROW),
      },
    },
  ]);
  await expect(chips(page, TASK).locator(t('ade-task-status'))).toHaveCount(0);
});

test('contract: an unseen finished session shows Newly finished until it is viewed', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: adeBoard(() => {}) },
    { channel: IPC.adeTaskSessions, response: sessionsWith({ unseen: true }) },
  ]);
  await expect(
    chips(page, TASK).locator(`${t('ade-task-status')}[data-kind="finished"]`),
  ).toHaveText('Newly finished');
});

test('several waits show up to three chips in rank order, then +N, and the tooltip lists all', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, [
    {
      channel: IPC.adeTaskBoard,
      response: boardEnded((b) => {
        const task = b.tasks.find((x) => x.id === TASK);
        if (!task) throw new Error(`${TASK} missing`);
        Object.assign(task, {
          needsYou: true,
          reminder: { kind: 'sync', at: 1_790_000_000_000 },
        });
      }),
    },
    { channel: IPC.adeTaskSessions, response: sessionsWith({ unseen: true }) },
  ]);
  const group = chips(page, TASK);
  await expect(group.locator(t('ade-task-status'))).toHaveText('Review requested');
  await expect(group.locator(t('ade-task-status-extra'))).toHaveText([
    'Uncommitted work',
    'Newly finished',
  ]);
  await expect(group.locator(t('ade-task-status-more'))).toHaveText('+1');
  await openTask(page, TASK);
  await page
    .locator(`${t('ade-panel')} ${t('ade-task-status')}`)
    .first()
    .hover();
  const tip = page.locator(t('tooltip-details'));
  for (const kind of ['Review requested', 'Uncommitted work', 'Newly finished', 'Stopped early']) {
    await expect(tip).toContainText(kind);
  }
});

test('a busy session with no hook event for 30 minutes shows No recent activity until the next event', async ({
  relaunch,
}) => {
  const running = adeFixture<{ sessions: WireSession[] }>('sessions').sessions.find(
    (s) => s.state === 'running' && s.mode === 'tui' && s.terminalId,
  );
  if (!running) throw new Error('fixture has no running terminal session');
  const task = String(running.taskId);
  // A running setup redraws the plan every second, so 31 minutes would cost 1860 window draws.
  const settled = adeBoard((b) => {
    for (const branch of b.branches) {
      const setup = branch.setup as { state: string } | null | undefined;
      if (setup?.state === 'running') setup.state = 'ready';
    }
  });
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: settled },
  ]);
  const idle = page.locator(`${card(task)} ${t('ade-status-cell')} [data-kind="idle long"]`);
  await emitAgentSessions(page, [String(running.terminalId)]);
  await emitAgentEvent(page, String(running.terminalId), 'UserPromptSubmit');
  await expect(idle).toHaveCount(0);
  await page.clock.fastForward(31 * 60_000);
  await expect(idle).toHaveText('No recent activity');
  await emitAgentEvent(page, String(running.terminalId), 'UserPromptSubmit');
  await expect(idle).toHaveCount(0);
});

test('viewing a finished session clears its wait', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: adeBoard(() => {}) },
    { channel: IPC.adeTaskSessions, response: sessionsWith({ unseen: true }) },
  ]);
  const finished = chips(page, TASK).locator(`${t('ade-task-status')}[data-kind="finished"]`);
  await expect(finished).toBeVisible();
  control.respond(IPC.adeTaskSessions, sessionsWith({ unseen: false }));
  await emitSessions(page);
  await expect(finished).toHaveCount(0);
});
