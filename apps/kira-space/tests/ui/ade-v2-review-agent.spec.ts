import { expect, reviewTest, test } from './fixtures';
import { adeFixture, openPlan, openSessions, revealHead } from './support/adeV2';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';
import { emitWailsEvent } from './support/mockRuntime';
import { openWindow } from './support/reviewWindow';

// UI half of adeflow TestReviewWindowAgentTransfer: the orchestrator's terminal moves into the
// review window and back, and the same results show. Contract ade-review-agent.

const t = (id: string) => `[data-testid="${id}"]`;
const OPENED = contract<{ opened: boolean; agentMoved: boolean }>(
  'ade-review-agent',
  'AdeTaskService.OpenReviewWindow#agent',
);
const NONE = contract<{ opened: boolean; agentMoved: boolean }>(
  'ade-review-agent',
  'AdeTaskService.OpenReviewWindow#none',
);
const wired = contract<{
  terminalId: string;
  cwd: string;
  terminal: { snapshot: string; status: string };
}>('ade-review-agent', 'AdeTaskService.ReviewAgentTake');
// The contract masks the backend's ids; the fixture session keeps its own.
const arrival = { ...wired, terminalId: 'term-orch', cwd: '~/kira-space/web-app' };
const claim = contract<{ data: string; end: number }>('agent-claim', 'TerminalService.Claim');
const HOLD = { end: 0, live: true };
const ADOPTED = { data: '', end: 0, truncated: false, exited: false };

function orchestrator(taskId: string) {
  return {
    id: 'orch1',
    agentSessionId: 'claude-orch1',
    provider: 'claude',
    mode: 'tui',
    state: 'running',
    activity: 'idle',
    background: 0,
    unseen: false,
    terminalId: 'term-orch',
    taskId,
    branchId: '',
    stepId: '',
    runId: '',
    resumes: '',
    cwd: '~/kira-space/web-app',
    sandbox: null,
    startedAt: 1_790_060_000_000,
    lastActiveAt: 1_790_067_000_000,
  };
}

/** The fixture sessions with the task's own replaced by one orchestrator. */
function sessionsWith(taskId: string) {
  const fx = adeFixture<{ sessions: { taskId: string }[] }>('sessions');
  return {
    channel: IPC.adeTaskSessions,
    response: {
      sessions: [...fx.sessions.filter((s) => s.taskId !== taskId), orchestrator(taskId)],
    },
  };
}

test('Review code sends the held orchestrator to the review window and leaves Show behind', async ({
  relaunch,
}) => {
  const { window: page, control } = await openPlan(relaunch, [
    sessionsWith('T_deps'),
    { channel: IPC.terminalClaim, response: claim },
    { channel: IPC.terminalHold, response: HOLD },
    { channel: IPC.terminalRelease, response: null },
    { channel: IPC.adeTaskOpenReviewWindow, response: OPENED },
  ]);
  await openSessions(page, 'T_deps');
  await expect(page.locator(t('repo-terminal-host'))).toBeVisible();

  await revealHead(page, 'T_deps', 'ade-card-review');
  await page.locator(`${t('ade-card')}[data-task-id="T_deps"] ${t('ade-card-review')}`).click();
  await expect.poll(() => calls(control, IPC.adeTaskOpenReviewWindow)).toHaveLength(1);
  expect(calls(control, IPC.terminalHold)[0]?.args).toMatchObject({ terminalId: 'term-orch' });
  expect(calls(control, IPC.adeTaskOpenReviewWindow)[0]?.args).toMatchObject({
    branchId: 'b_deps',
    agent: { sessionId: 'orch1', terminalId: 'term-orch', terminal: { status: 'running' } },
  });
  await expect(page.locator(t('ade-tui-show'))).toBeVisible();
  await expect(page.locator(t('repo-terminal-host'))).toHaveCount(0);
  expect(calls(control, IPC.terminalRelease)).toHaveLength(0);
});

test('a refused move keeps the terminal here and ends the hold', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, [
    sessionsWith('T_deps'),
    { channel: IPC.terminalClaim, response: claim },
    { channel: IPC.terminalHold, response: HOLD },
    { channel: IPC.terminalRelease, response: null },
    { channel: IPC.adeTaskOpenReviewWindow, response: NONE },
  ]);
  await openSessions(page, 'T_deps');
  await expect(page.locator(t('repo-terminal-host'))).toBeVisible();

  await revealHead(page, 'T_deps', 'ade-card-review');
  await page.locator(`${t('ade-card')}[data-task-id="T_deps"] ${t('ade-card-review')}`).click();
  await expect.poll(() => calls(control, IPC.terminalRelease)).toHaveLength(1);
  await expect(page.locator(t('repo-terminal-host'))).toBeVisible();
  await expect(page.locator(t('ade-tui-show'))).toHaveCount(0);
});

reviewTest(
  'the review window adopts the arrived orchestrator and returns it on close',
  async ({ relaunch }) => {
    const { page, control } = await openWindow(
      relaunch,
      [],
      [
        sessionsWith('T_bill'),
        { channel: IPC.adeTaskReviewAgentTake, response: arrival },
        { channel: IPC.terminalAdopt, response: ADOPTED },
        { channel: IPC.terminalHold, response: HOLD },
        { channel: IPC.terminalRelease, response: null },
        { channel: IPC.adeTaskReturnReviewAgent, response: null },
      ],
    );
    await expect.poll(() => calls(control, IPC.terminalAdopt)).toHaveLength(1);
    expect(calls(control, IPC.terminalAdopt)[0]?.args).toMatchObject({
      terminalId: arrival.terminalId,
    });
    const pane = page.locator(t('ade-review-agent'));
    await expect(pane.locator(t('repo-terminal-host'))).toBeVisible();
    await expect(pane.locator('.xterm-rows')).toContainText(arrival.terminal.snapshot);

    await emitWailsEvent(page, IPC.windowFlushBeforeClose, {});
    await expect.poll(() => control.log().some((e) => e.channel === IPC.windowFlushed)).toBe(true);
    const log = control.log().map((e) => e.channel);
    expect(log.indexOf(IPC.adeTaskReturnReviewAgent)).toBeGreaterThan(-1);
    expect(log.indexOf(IPC.adeTaskReturnReviewAgent)).toBeLessThan(log.indexOf(IPC.windowFlushed));
    expect(calls(control, IPC.adeTaskReturnReviewAgent)[0]?.args).toMatchObject({
      terminalId: arrival.terminalId,
      terminal: { status: 'running' },
    });
    await expect(pane.locator(t('repo-terminal-host'))).toHaveCount(0);
  },
);

reviewTest(
  'a review window with no running orchestrator says so and offers Start',
  async ({ relaunch }) => {
    const { page } = await openWindow(relaunch, [], [sessionsWith('T_other')]);
    const pane = page.locator(t('ade-review-agent'));
    await expect(pane.locator(t('ade-review-agent-off'))).toBeVisible();
    await expect(pane.locator(t('ade-orchestrator-start'))).toBeVisible();
  },
);
