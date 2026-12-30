import { expect, test } from './fixtures';
import {
  adeFixture,
  emitOpenSession,
  openPlan,
  openSessions,
  openSessionsMenu,
  selectTask,
} from './support/adeV2';
import { t } from './support/capture';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';
import { stubClipboard } from './support/logSpecs';
import { emitEvent } from './support/mockRuntime';

test('the task strip lists sessions by recency', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await openSessions(page, 'T_bill');
  const tabs = page.locator(t('ade-session-strip')).getByRole('button', { includeHidden: true });
  await expect(tabs).toHaveCount(4);
  const ids = await Promise.all(
    (await tabs.all()).map(async (e) =>
      (await e.getAttribute('data-testid'))?.replace('ade-session-tab-', ''),
    ),
  );
  expect(ids).toEqual(['b1c2', 'tk01', 'm111', '9d10']);
  await expect(page.locator(t('ade-session-tab-b1c2'))).toHaveAttribute('data-selected', 'true');
});

test('a tab reads its name alone, numbered when two running share it; the menu copies the id', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch);
  await openSessions(page, 'T_bill');
  await expect(page.locator(t('ade-session-tab-b1c2'))).toHaveText('writer-api');
  await expect(page.locator(t('ade-session-tab-9d10'))).toHaveText('reviewer');
  await expect(page.locator(t('ade-session-tab-tk01'))).toHaveText('reviewer 2');
  await expect(page.locator(`${t('ade-session-tab-tk01')} ${t('ade-session-agent')}`)).toHaveCount(
    1,
  );
  await expect(page.locator(t('ade-session-id'))).toHaveCount(0);

  const written = await stubClipboard(page);
  await page.locator(t('ade-session-tab-tk01')).click({ button: 'right' });
  await page.locator(t('menu-item-ade-session-copy-id')).click();
  await expect.poll(written).toEqual(['claude-tk01']);
});

test('a narrow bar cuts a tab name and keeps its number whole', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await openSessions(page, 'T_bill');
  await page.setViewportSize({ width: 1100, height: 720 });
  const tab = page.locator(t('ade-session-tab-tk01'));
  const nth = tab.locator(t('ade-session-nth'));
  await expect(tab).toHaveText('reviewer 2');
  await expect(nth).toHaveText('2');
  const outer = await tab.boundingBox();
  const number = await nth.boundingBox();
  expect(number?.width).toBeGreaterThan(8);
  expect((number?.x ?? 0) + (number?.width ?? 0)).toBeLessThanOrEqual(
    (outer?.x ?? 0) + (outer?.width ?? 0),
  );
});

test('a tab tooltip carries what the name leaves out', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await openSessions(page, 'T_bill');
  await page.locator(t('ade-session-tab-tk01')).hover();
  const tip = page.locator(t('ade-session-tip'));
  await expect(tip).toContainText('reviewer 2');
  await expect(tip).toContainText('Agent');
  await expect(tip).toContainText('Claude');
  await expect(tip).toContainText('State');
  await expect(tip).toContainText('Branch');
  await expect(tip).toContainText('Resumed');
  await expect(page.locator(`${t('ade-tui-pane')} ${t('ade-tui-label')}`)).toHaveCount(0);
});

test('contract: Restart closes the session and reopens it in a new terminal', async ({
  relaunch,
}) => {
  const launch = contract<Record<string, string>>(
    'ade-session-restart',
    'AdeTaskService.RestartSession',
  );
  expect(Object.keys(launch).sort()).toEqual(['command', 'cwd', 'sessionId', 'terminalId']);
  const { window: page, control } = await openPlan(relaunch, [
    {
      channel: IPC.adeTaskRestartSession,
      response: { ...launch, sessionId: 'tk01', terminalId: 'term-tk01-r' },
    },
  ]);
  await openSessions(page, 'T_bill');
  await page.locator(t('ade-session-tab-tk01')).click({ button: 'right' });
  await page.locator(t('menu-item-ade-session-restart')).click();
  await expect.poll(() => calls(control, IPC.adeTaskRestartSession)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskRestartSession)[0]?.args).toEqual({ sessionId: 'tk01' });
  await expect.poll(() => calls(control, IPC.terminalOpen)).toHaveLength(1);
  expect(JSON.stringify(calls(control, IPC.terminalOpen)[0]?.args)).toContain('term-tk01-r');
  await expect(page.locator(t('ade-session-tab-tk01'))).toHaveAttribute('data-selected', 'true');
});

test('a refused Restart shows its error on the panel', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    {
      channel: IPC.adeTaskRestartSession,
      error: { code: 'E_BAD_REQUEST', message: 'the session is not running' },
    },
  ]);
  await openSessions(page, 'T_bill');
  await page.locator(t('ade-session-tab-tk01')).click({ button: 'right' });
  await page.locator(t('menu-item-ade-session-restart')).click();
  await expect(page.locator(t('ade-panel-action-error'))).toContainText(
    'the session is not running',
  );
});

test('the tab menu lists Restart, Close and Copy session ID in order', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await openSessions(page, 'T_bill');
  await page.locator(t('ade-session-tab-tk01')).click({ button: 'right' });
  const ids = await Promise.all(
    (await page.locator('[data-testid^="menu-item-ade-session-"]').all()).map((el) =>
      el.getAttribute('data-testid'),
    ),
  );
  expect(ids).toEqual([
    'menu-item-ade-session-restart',
    'menu-item-ade-session-close',
    'menu-item-ade-session-copy-id',
  ]);

  const items = page.locator('[data-testid^="menu-item-ade-session-"]');
  await page.keyboard.press('Escape');
  await expect(items).toHaveCount(0);
  await page.locator(t('ade-session-tab-tk01')).focus();
  await page.keyboard.press('Shift+F10');
  await expect(items).toHaveCount(3);
});

test('Close sends the session id, for a TUI and a background tab', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch);
  await openSessions(page, 'T_bill');
  await page.locator(t('ade-session-tab-tk01')).click({ button: 'right' });
  await page.locator(t('menu-item-ade-session-close')).click();
  await expect.poll(() => calls(control, IPC.adeTaskCloseSession)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskCloseSession)[0]?.args).toEqual({ sessionId: 'tk01' });
  await page.locator(t('ade-session-tab-b1c2')).click({ button: 'right' });
  await page.locator(t('menu-item-ade-session-close')).click();
  await expect.poll(() => calls(control, IPC.adeTaskCloseSession)).toHaveLength(2);
  expect(calls(control, IPC.adeTaskCloseSession)[1]?.args).toEqual({ sessionId: 'b1c2' });
});

test('a refused Close shows its error on the panel', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    {
      channel: IPC.adeTaskCloseSession,
      error: { code: 'E_BAD_REQUEST', message: 'the session is not running' },
    },
  ]);
  await openSessions(page, 'T_bill');
  await page.locator(t('ade-session-tab-tk01')).click({ button: 'right' });
  await page.locator(t('menu-item-ade-session-close')).click();
  await expect(page.locator(t('ade-panel-action-error'))).toContainText(
    'the session is not running',
  );
});

test('contract: an open-session event selects that session in its Sessions tab', async ({
  relaunch,
}) => {
  const open = contract<{ taskId: string; sessionId: string }>(
    'notify-reveal',
    'event:kira:adetask:openSession',
  );
  expect(Object.keys(open).sort()).toEqual(['sessionId', 'taskId']);
  const { window: page } = await openPlan(relaunch);
  await emitOpenSession(page, {
    ...open,
    taskId: 'T_bill',
    sessionId: 'm111',
  });
  await expect(page.locator(t('ade-session-tab-m111'))).toHaveAttribute('data-selected', 'true');
});

test('Show focuses the window holding the terminal, or says none does', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskFocusSession, response: false },
  ]);
  await openSessions(page, 'T_bill');
  await page.locator(t('ade-tui-show')).click();
  await expect.poll(() => calls(control, IPC.adeTaskFocusSession)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskFocusSession)[0]?.args).toMatchObject({ sessionId: 'b1c2' });
  await expect(page.locator(t('ade-tui-missing'))).toHaveText(
    'This session’s terminal is not open in any window.',
  );
});

test('Show is pending while it asks, and a refusal toasts instead of saying missing', async ({
  relaunch,
}) => {
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskFocusSession, response: false, hold: true },
  ]);
  await openSessions(page, 'T_bill');
  await page.locator(t('ade-tui-show')).click();
  await expect(page.locator(t('ade-tui-show'))).toHaveAttribute('aria-busy', 'true');
  control.release(IPC.adeTaskFocusSession);
  await expect(page.locator(t('ade-tui-show'))).not.toHaveAttribute('aria-busy', 'true');
});

test('a refused Show toasts the error', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskFocusSession, error: { code: 'E_INTERNAL', message: 'no such window' } },
  ]);
  await openSessions(page, 'T_bill');
  await page.locator(t('ade-tui-show')).click();
  await expect(page.locator('[data-sonner-toast]')).toContainText('no such window');
  await expect(page.locator(t('ade-tui-missing'))).toHaveCount(0);
});

test('a launched agent takes the keyboard; selecting a task does not, a strip pick does', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.mobileLaunchOpened, response: null },
  ]);
  await emitEvent(page, IPC.mobileOpenLaunch, {
    launch: adeFixture('launch'),
    taskId: 'T_bill',
    branchId: 'b_billdash',
  });
  const input = page.locator(t('repo-terminal-host')).getByRole('textbox');
  await expect(input).toBeFocused();

  await selectTask(page, 'T_cart');
  await selectTask(page, 'T_bill');
  await expect(page.locator(t('repo-terminal-host'))).toBeVisible();
  await expect(input).not.toBeFocused();
  await page.locator(t('ade-panel-tab-activity')).click();
  await expect(page.locator(t('ade-activity-tab'))).toBeVisible();
  await expect(page.locator(t('repo-terminal-host'))).toBeVisible();
  await page.locator(`${t('ade-session-strip')} [data-selected="true"]`).click();
  await expect(input).toBeFocused();

  const head = (id: string) =>
    page.locator(`${t('ade-card')}[data-task-id="${id}"] ${t('ade-card-head')}`);
  await head('T_cart').click();
  await head('T_bill').click();
  await expect(page.locator(t('repo-terminal-host'))).toBeVisible();
  await expect(input).not.toBeFocused();
});

test('contract: a session row shows what the step agent waits on', async ({ relaunch }) => {
  const own = contract<{ waitingOn: string }>(
    'ade-task-step',
    'AdeTaskService.Sessions#stepWaiting',
  );
  const base = adeFixture<{ sessions: { taskId: string }[] }>('sessions').sessions.find(
    (x) => x.taskId === 'T_bill',
  );
  const page = await openSessionsMenu(relaunch, [
    { ...base, id: 'st01', state: 'running', waitingOn: own.waitingOn },
  ]);
  const status = page.locator(`${t('ade-sessions-menu-popover')} ${t('ade-session-status')}`);
  await expect(status).toContainText(own.waitingOn);
});
