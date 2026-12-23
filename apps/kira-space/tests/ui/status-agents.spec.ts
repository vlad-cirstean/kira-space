import type { UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import { test } from './fixtures';
import { adeV2Control, emitAgentEvent, emitAgentSessions, FIXED_NOW } from './support/adeV2';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';
import type { ControlSnapshot } from './support/types';

// Contract ade-sessions-running, backend half: adeflow TestRunningSessionsList. The status bar
// counts running ADE agents.

const t = (id: string) => `[data-testid="${id}"]`;
const MINUTE = 60_000;

const PLACES = [
  { id: 'qa01', terminalId: 'term-qa01', taskId: 'T_auth', branchId: 'b_auth' },
  { id: 'qa02', terminalId: '', taskId: 'T_search', branchId: 'b_search' },
  { id: 'qa03', terminalId: '', taskId: 'T_cart', branchId: 'b_cart' },
];

function sessions(running = true): unknown {
  const fx = contract<{ sessions: Record<string, unknown>[] }>(
    'ade-sessions-running',
    'AdeTaskService.Sessions#mixed',
  );
  return {
    sessions: (running ? fx.sessions : fx.sessions.map((s) => ({ ...s, state: 'stopped' }))).map(
      (s, i) => ({
        ...s,
        ...PLACES[i],
        unseen: false,
        stepId: '',
        runId: '',
        cwd: '/tmp/work',
        startedAt: FIXED_NOW - 60 * MINUTE * (i + 1),
        lastActiveAt: FIXED_NOW - 5 * MINUTE * (i + 1),
      }),
    ),
  };
}

const control = (extra: readonly ControlSnapshot[] = []): ControlSnapshot[] => {
  const base: ControlSnapshot[] = [
    { channel: IPC.windowsEnsure, response: { mode: 'git' } },
    { channel: IPC.adeTaskSessions, response: sessions() },
  ];
  const overridden = new Set(extra.map((e) => e.channel));
  return adeV2Control([...base.filter((e) => !overridden.has(e.channel)), ...extra]);
};

const item = (page: UiPage) => page.locator(t('status-agents'));

test('contract: the bar counts the running agents in git mode and the tooltip counts them by activity', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: control(), clockTime: FIXED_NOW });
  await expect(item(page)).toHaveText('2');
  await emitAgentSessions(page, ['term-qa01']);
  await emitAgentEvent(page, 'term-qa01', 'UserPromptSubmit');
  await expect(item(page)).toHaveAttribute('data-kind', 'working');
  await expect(item(page)).toHaveAttribute('aria-label', 'Running agents: 2 agents');
  await expect(item(page).locator('.codicon-robot')).toHaveCount(1);
  await item(page).hover();
  const tip = page.locator(t('tooltip-details'));
  await expect(tip.locator(t('tooltip-details-title'))).toHaveText('Running agents');
  await expect(tip.locator(t('tooltip-details-row'))).toHaveCount(2);
  await expect(tip.locator(`${t('tooltip-details-row')}[data-label="Working"]`)).toHaveText(
    /Working\s*1/,
  );
  await expect(tip.locator(`${t('tooltip-details-row')}[data-label="Idle"]`)).toHaveText(
    /Idle\s*1/,
  );
  await expect(tip.locator(t('tooltip-details-hint'))).toHaveText(
    'Click to open the most urgent session.',
  );
});

test('contract: an agent asking for input turns the item to a warning', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: control(), clockTime: FIXED_NOW });
  await expect(item(page)).toHaveText('2');
  await emitAgentSessions(page, ['term-qa01']);
  await emitAgentEvent(page, 'term-qa01', 'Notification');
  await expect(item(page)).toHaveAttribute('data-kind', 'input');
  await expect(item(page)).toHaveAttribute('data-tone', 'warn');
  await expect(item(page)).toHaveAttribute(
    'aria-label',
    'Running agents: 2 agents and 1 needs input',
  );
});

test('contract: no running agent hides the item', async ({ relaunch }) => {
  const { window: page } = await relaunch({
    control: control([{ channel: IPC.adeTaskSessions, response: sessions(false) }]),
    clockTime: FIXED_NOW,
  });
  await expect(page.locator(t('status-bar'))).toBeVisible();
  await expect(item(page)).toHaveCount(0);
});

test('contract: a click opens the most urgent session', async ({ relaunch }) => {
  const { window: page, control: ipc } = await relaunch({
    control: control(),
    clockTime: FIXED_NOW,
  });
  await expect(item(page)).toHaveText('2');
  await emitAgentSessions(page, ['term-qa01']);
  await emitAgentEvent(page, 'term-qa01', 'Notification');
  await expect(item(page)).toHaveAttribute('data-kind', 'input');
  await item(page).click();
  await expect(page.locator(`${t('mode-tab')}[data-mode="ade"]`)).toHaveAttribute(
    'aria-pressed',
    'true',
  );
  await expect.poll(() => calls(ipc, IPC.adeTaskFocusSession)).toHaveLength(1);
  expect(calls(ipc, IPC.adeTaskFocusSession)[0]?.args).toMatchObject({
    sessionId: 'qa01',
    taskId: 'T_auth',
  });
  await expect(page.locator('[data-slot="popover-content"]')).toHaveCount(0);
});

test('contract: with no window holding the terminal the click opens it on its task', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({
    control: control([{ channel: IPC.adeTaskFocusSession, response: false }]),
    clockTime: FIXED_NOW,
  });
  await expect(item(page)).toHaveText('2');
  await emitAgentSessions(page, ['term-qa01']);
  await emitAgentEvent(page, 'term-qa01', 'Notification');
  await expect(item(page)).toHaveAttribute('data-kind', 'input');
  await item(page).click();
  await expect(page.locator(t('ade-panel'))).toBeVisible();
  await expect(page.locator(t('ade-session-tab-qa01'))).toHaveAttribute('data-selected', 'true');
});
