import { expect, test, type UiLocator, type UiPage } from './fixtures';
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

// Four waits, the labels long enough that the card's column cannot hold them all.
const fourWaits = (step: string) => [
  {
    channel: IPC.adeTaskBoard,
    response: boardEnded((b) => {
      const task = b.tasks.find((x) => x.id === TASK);
      if (!task) throw new Error(`${TASK} missing`);
      Object.assign(task, {
        step,
        needsYou: true,
        reminder: { kind: 'sync', at: 1_790_000_000_000 },
      });
    }),
  },
  { channel: IPC.adeTaskSessions, response: sessionsWith({ unseen: true }) },
];

const BADGES = ['ade-task-status', 'ade-task-status-extra', 'ade-task-status-more'];

// Every badge of the card's cell is drawn whole, inside the cell.
async function expectWholeBadges(group: UiLocator) {
  const cell = await group.boundingBox();
  if (!cell) throw new Error('no status cell');
  for (const id of BADGES) {
    for (const badge of await group.locator(t(id)).all()) {
      await expect(badge).toHaveCSS('text-overflow', 'clip');
      const box = await badge.boundingBox();
      if (!box) throw new Error(`${id} has no box`);
      expect(box.x).toBeGreaterThanOrEqual(cell.x - 0.5);
      expect(box.x + box.width).toBeLessThanOrEqual(cell.x + cell.width + 0.5);
    }
  }
}

test('several waits show whole chips in rank order, then +N, and the tooltip lists all', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, fourWaits(''));
  const group = chips(page, TASK);
  await expect(group.locator(t('ade-task-status'))).toHaveText('Review requested');
  await expect(group.locator(t('ade-task-status-extra'))).toHaveText(['Uncommitted work']);
  await expect(group.locator(t('ade-task-status-more'))).toHaveText('+2');
  await expectWholeBadges(group);
  await group.locator(t('ade-task-status-more')).hover();
  const tip = page.locator(t('tooltip-details'));
  const kinds = ['Review requested', 'Uncommitted work', 'Newly finished', 'Stopped early'];
  for (const kind of kinds) await expect(tip).toContainText(kind);

  // The side panel's cell has the room for three.
  await openTask(page, TASK);
  const panel = page.locator(t('ade-panel'));
  await expect(panel.locator(t('ade-task-status'))).toHaveText('Review requested');
  await expect(panel.locator(t('ade-task-status-extra'))).toHaveText([
    'Uncommitted work',
    'Newly finished',
  ]);
  await expect(panel.locator(t('ade-task-status-more'))).toHaveText('+1');
  await panel.locator(t('ade-task-status')).first().hover();
  for (const kind of kinds) await expect(tip).toContainText(kind);
});

test('a long step gives way to the most urgent chip, which stays whole', async ({ relaunch }) => {
  const step = 'Reconciling the cart totals with the ledger';
  const { window: page } = await openPlan(relaunch, fourWaits(step));
  const group = chips(page, TASK);
  await expect(group.locator(t('ade-task-step'))).toHaveText(step);
  await expect(group.locator(t('ade-task-status'))).toHaveText('Review requested');
  await expect(group.locator(t('ade-task-status-more'))).toHaveText('+3');
  await expectWholeBadges(group);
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
  // The card's column has no room for it beside the more urgent waits; the side panel's has.
  await openTask(page, task);
  const idle = page.locator(`${t('ade-panel')} ${t('ade-status-cell')} [data-kind="idle long"]`);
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
