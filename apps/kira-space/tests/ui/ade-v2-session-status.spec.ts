// Contract ade-session-status, backend half: adeflow TestSessionStatusBackgroundAndUnseen.
import type { Locator, Page } from '@playwright/test';
import { AGENT_CASES, type AgentCase, sessionsOf } from '../support/taskAgentState';
import { expect, test } from './fixtures';
import {
  adeBoard,
  adeFixture,
  emitAgentEvent,
  emitAgentSessions,
  emitSessions,
  openPlan,
  openSessions,
} from './support/adeV2';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';
import { emitWailsEvent } from './support/mockRuntime';

// A session with background tasks still works; a finished, unviewed one is unseen until its pane
// shows in a focused window.

const t = (id: string) => `[data-testid="${id}"]`;
const TERMINAL = 'term-tk01';

interface WireSession extends Record<string, unknown> {
  id: string;
}

function sessionsAt(key: 'background' | 'unseen' | 'seen'): unknown {
  const fx = contract<{ sessions: WireSession[] }>(
    'ade-session-status',
    `AdeTaskService.Sessions#${key}`,
  ).sessions[0];
  const base = adeFixture<{ sessions: WireSession[] }>('sessions').sessions.find(
    (s) => s.id === 'tk01',
  );
  if (!fx || !base) throw new Error('fixture session missing');
  return {
    sessions: [
      {
        ...base,
        activity: fx.activity,
        background: fx.background,
        unseen: fx.unseen,
      },
    ],
  };
}

const sessionsControl = (key: 'background' | 'unseen' | 'seen') => [
  { channel: IPC.adeTaskSessions, response: sessionsAt(key) },
  { channel: IPC.mobileLaunchOpened, response: null },
];

const tabIcon = (page: Page) => page.locator(`${t('ade-session-tab-tk01')} [data-activity]`);
const item = (page: Page) => page.locator(t('status-agents'));
const cardState = (page: Page) =>
  page.locator(`${t('ade-card')}[data-task-id="T_bill"] ${t('ade-card-sessions')}`);

test('contract: a Stop with background tasks left keeps the session working until the last Stop', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, sessionsControl('seen'));
  await openSessions(page, 'T_bill');
  await emitAgentSessions(page, [TERMINAL]);
  await emitAgentEvent(page, TERMINAL, 'SessionStart');
  await emitAgentEvent(page, TERMINAL, 'UserPromptSubmit');
  await emitAgentEvent(page, TERMINAL, 'Stop', '', { background: 2 });
  await expect(tabIcon(page)).toHaveAttribute('data-activity', 'working');
  await expect(item(page)).toHaveAttribute('data-kind', 'working');
  await expect(cardState(page)).toHaveAttribute('data-state', 'running');

  await emitAgentEvent(page, TERMINAL, 'PreToolUse', '', { agentId: 'a1' });
  await emitAgentEvent(page, TERMINAL, 'SubagentStop', '', { agentId: 'a1', background: 1 });
  await expect(tabIcon(page)).toHaveAttribute('data-activity', 'working');

  await emitAgentEvent(page, TERMINAL, 'UserPromptSubmit');
  await emitAgentEvent(page, TERMINAL, 'Stop', '', { background: 0 });
  await expect(tabIcon(page)).toHaveAttribute('data-activity', 'idle');
  await expect(item(page)).toHaveAttribute('data-kind', 'idle');
});

test('contract: a window opened after the last event reads the background count from the wire', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, sessionsControl('background'));
  await openSessions(page, 'T_bill');
  await expect(tabIcon(page)).toHaveAttribute('data-activity', 'working');
  await expect(item(page)).toHaveAttribute('data-kind', 'working');
});

test('contract: a finished session nobody viewed shows unseen everywhere until its pane is shown', async ({
  relaunch,
}) => {
  const { window: page, control } = await openPlan(relaunch, sessionsControl('unseen'));
  await expect(cardState(page)).toHaveAttribute('data-state', 'unseen');
  await openSessions(page, 'T_bill');
  await expect(tabIcon(page)).toHaveAttribute('data-activity', 'unseen');
  await page.locator(t('ade-session-tab-tk01')).hover();
  await expect(page.locator(t('ade-session-tip'))).toContainText('Finished, not viewed');

  await page.waitForTimeout(800);
  expect(calls(control, IPC.adeTaskMarkSessionSeen)).toHaveLength(0);

  await emitWailsEvent(page, IPC.mobileOpenLaunch, {
    launch: adeFixture('launch'),
    taskId: 'T_bill',
    branchId: 'b_billdash',
  });
  await expect(page.locator(t('ade-tui-pane'))).toBeVisible();
  await expect.poll(() => calls(control, IPC.adeTaskMarkSessionSeen).length).toBeGreaterThan(0);
  expect(calls(control, IPC.adeTaskMarkSessionSeen)[0]?.args).toEqual({ sessionId: 'tk01' });

  control.respond(IPC.adeTaskSessions, sessionsAt('seen'));
  await emitSessions(page);
  await expect(tabIcon(page)).toHaveAttribute('data-activity', 'idle');
  await expect(cardState(page)).toHaveAttribute('data-state', 'open');

  const stopped = sessionsAt('seen') as { sessions: WireSession[] };
  for (const sess of stopped.sessions) sess.state = 'stopped';
  control.respond(IPC.adeTaskSessions, stopped);
  await emitSessions(page);
  await expect(cardState(page)).toHaveAttribute('data-state', 'none');
});

test('the task agent indicator follows the shared table on the card and the shelf row', async ({
  relaunch,
}) => {
  const first = AGENT_CASES[0];
  if (!first) throw new Error('no cases');
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskSessions, response: { sessions: sessionsOf('T_csv', first) } },
  ]);
  const show = async (c: AgentCase) => {
    control.respond(IPC.adeTaskSessions, {
      sessions: [...sessionsOf('T_csv', c), ...sessionsOf('T_spike', c)],
    });
    await emitSessions(page);
  };
  const expectMark = async (where: Locator, c: AgentCase) => {
    await expect(where, c.name).toHaveAttribute('data-state', c.state);
    await expect(where, c.name).toHaveAttribute('aria-label', c.tip);
    await expect(where.locator('[data-glyph]'), c.name).toHaveAttribute('data-glyph', c.glyph);
    const count = where.locator(t('task-sessions-count'));
    if (c.count) await expect(count, c.name).toHaveText(c.count);
    else await expect(count, c.name).toHaveCount(0);
  };
  await page.locator(t('ade-load-all')).click();
  const csv = page.locator(`${t('ade-card')}[data-task-id="T_csv"] ${t('ade-card-sessions')}`);
  for (const c of AGENT_CASES) {
    await show(c);
    await expectMark(csv, c);
  }
  await page.locator(t('ade-tab-later')).click();
  const shelf = page.locator(
    `${t('ade-shelf-row')}[data-task-id="T_spike"] ${t('ade-card-sessions')}`,
  );
  for (const c of AGENT_CASES.filter((x) => x.state === 'open' || x.state === 'none')) {
    await show(c);
    await expectMark(shelf, c);
  }
});

test('a review task has no agent indicator', async ({ relaunch }) => {
  const withReview = adeBoard((b) => {
    (b.plan as { day: Record<string, string> }).day.R_sara = '2026-09-24';
  });
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: withReview },
  ]);
  await expect(page.locator(`${t('ade-card')}[data-task-id="R_sara"]`)).toBeVisible();
  await expect(
    page.locator(`${t('ade-card')}[data-task-id="R_sara"] ${t('ade-card-sessions')}`),
  ).toHaveCount(0);
});
