import { TIMING } from '@workbench/behaviour/timing';
import { expect, settle, test, type UiPage } from './fixtures';
import {
  adeFixture,
  emitAgentEvent,
  emitOpenSession,
  openPlan,
  openSessions,
} from './support/adeV2';
import { t } from './support/capture';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';

// The one session button of a task: New session, then sessions Running and Stopped, a filter from 6
// sessions, keyboard, row menu. UI only.

const rowOf = (id: string) => `${t('ade-sessions-row')}[data-session-id="${id}"]`;

async function rowIds(page: UiPage): Promise<(string | null)[]> {
  const rows = page.locator(`${t('ade-sessions-menu-popover')} ${t('ade-sessions-row')}`);
  return Promise.all((await rows.all()).map((e) => e.getAttribute('data-session-id')));
}

test('one button without a label opens New session, then Running and Stopped', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch);
  await openSessions(page, 'T_bill');
  const trigger = page.locator(t('ade-sessions-menu-trigger'));
  await expect(trigger).toHaveText('');
  await trigger.click();
  await expect(page.locator(t('ade-sessions-menu-popover'))).toBeVisible();
  await expect(page.locator(t('ade-sessions-new'))).toHaveText('New session…');
  await expect(page.locator(rowOf('b1c2'))).toHaveAttribute('data-highlighted', '');
  expect(await rowIds(page)).toEqual(['b1c2', 'tk01', 'm111', '9d10', 'rv01', 'sp11']);
  await expect(page.locator('[data-slot="command-group-heading"]')).toHaveText([
    'Running 4',
    'Stopped 2',
  ]);
  // A tight list: the names and their places, no empty half.
  const popover = await page.locator(t('ade-sessions-menu-popover')).boundingBox();
  expect(Math.round(popover?.width ?? 0)).toBe(340);
  await expect(page.locator(rowOf('b1c2'))).toContainText('web-app');
});

test('New session opens the launch menu', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await openSessions(page, 'T_bill');
  await page.locator(t('ade-sessions-menu-trigger')).click();
  await page.locator(t('ade-sessions-new')).click();
  await expect(page.locator(t('ade-sessions-menu-popover'))).toHaveCount(0);
  await expect(
    page.locator('[data-testid^="menu-item-ade-task-launch-agent-"]').first(),
  ).toBeVisible();
});

test('with no session the button opens the launch menu at once', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskSessions, response: { sessions: [] } },
  ]);
  await openSessions(page, 'T_bill');
  await expect(page.locator(t('ade-sessions-empty'))).toBeVisible();
  await page.locator(t('ade-sessions-menu-trigger')).click();
  await expect(page.locator(t('ade-sessions-menu-popover'))).toHaveCount(0);
  await expect(
    page.locator('[data-testid^="menu-item-ade-task-launch-agent-"]').first(),
  ).toBeVisible();
});

test('the dropdown works from the keyboard and Take over runs on Enter', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch);
  await openSessions(page, 'T_bill');
  await page.locator(t('ade-sessions-menu-trigger')).focus();
  await page.keyboard.press('Enter');
  await expect(page.locator(t('ade-sessions-menu-popover'))).toBeVisible();
  await expect(page.locator(t('ade-sessions-menu-filter'))).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await expect(page.locator(`${t('ade-sessions-row')}[data-highlighted]`)).toHaveCount(1);
  await page.keyboard.press('End');
  await expect(page.locator(rowOf('sp11'))).toHaveAttribute('data-highlighted', '');
  await expect(page.locator(`${rowOf('sp11')} ${t('ade-sessions-row-hint')}`)).toHaveText(
    'Take over',
  );
  await page.keyboard.press('Enter');
  await expect(page.locator(t('ade-sessions-menu-popover'))).toHaveCount(0);
  await expect.poll(() => calls(control, IPC.adeTaskTakeOver)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskTakeOver)[0]?.args).toMatchObject({ sessionId: 'sp11' });
});

test('a taken over session leaves the dropdown closed while the list still says stopped', async ({
  relaunch,
}) => {
  const launch = { ...adeFixture<Record<string, unknown>>('launch'), sessionId: 'sp11' };
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskTakeOver, response: launch },
  ]);
  await openSessions(page, 'T_bill');
  await page.locator(t('ade-sessions-menu-trigger')).click();
  await page.locator(rowOf('sp11')).click();
  await expect.poll(() => calls(control, IPC.adeTaskTakeOver)).toHaveLength(1);
  await settle(page, 'the take over lands and the panel draws it', 300);
  await expect(page.locator(t('ade-sessions-menu-popover'))).toHaveCount(0);
});

test('a second click on the trigger closes the dropdown', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await openSessions(page, 'T_bill');
  const trigger = page.locator(t('ade-sessions-menu-trigger'));
  await trigger.click();
  await expect(page.locator(t('ade-sessions-menu-popover'))).toBeVisible();
  await trigger.click();
  await settle(page, 'a reopen would draw in the next frame');
  await expect(page.locator(t('ade-sessions-menu-popover'))).toHaveCount(0);
});

test('a press outside the dropdown closes it and reaches what is under', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await openSessions(page, 'T_bill');
  const tab = page.locator(t('ade-session-tab-m111'));
  await expect(tab).not.toHaveAttribute('data-selected', 'true');
  await page.locator(t('ade-sessions-menu-trigger')).click();
  await expect(page.locator(t('ade-sessions-menu-popover'))).toBeVisible();
  await tab.click();
  await expect(page.locator(t('ade-sessions-menu-popover'))).toHaveCount(0);
  await expect(tab).toHaveAttribute('data-selected', 'true');
});

test('a right press on a branch row closes the dropdown and opens the row menu', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch);
  await openSessions(page, 'T_bill');
  await page.locator(t('ade-sessions-menu-trigger')).click();
  await expect(page.locator(t('ade-sessions-menu-popover'))).toBeVisible();
  await page.locator(`${t('ade-branch-row')}[data-branch-id="b_auth"]`).click({ button: 'right' });
  await expect(page.locator(t('ade-sessions-menu-popover'))).toHaveCount(0);
  await expect(page.locator(t('context-menu'))).toBeVisible();
});

test('Escape closes the dropdown and returns focus to the trigger', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await openSessions(page, 'T_bill');
  await page.locator(t('ade-sessions-menu-trigger')).click();
  await expect(page.locator(t('ade-sessions-menu-popover'))).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.locator(t('ade-sessions-menu-popover'))).toHaveCount(0);
  await expect(page.locator(t('ade-sessions-menu-trigger'))).toBeFocused();
});

test('a running row selects its strip tab and closes the dropdown', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await openSessions(page, 'T_bill');
  await page.locator(t('ade-sessions-menu-trigger')).click();
  await page.locator(rowOf('m111')).click();
  await expect(page.locator(t('ade-sessions-menu-popover'))).toHaveCount(0);
  await expect(page.locator(t('ade-session-tab-m111'))).toHaveAttribute('data-selected', 'true');
  await page.locator(t('ade-sessions-menu-trigger')).click();
  await page.locator(rowOf('b1c2')).hover();
  await page.keyboard.press('Enter');
  await expect(page.locator(t('ade-session-tab-b1c2'))).toHaveAttribute('data-selected', 'true');
});

test('the filter shows from 6 rows and narrows by id; no match says so', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await openSessions(page, 'T_bill');
  await page.locator(t('ade-sessions-menu-trigger')).click();
  const filter = page.locator(t('ade-sessions-menu-filter'));
  await filter.fill('sp11');
  expect(await rowIds(page)).toEqual(['sp11']);
  await expect(page.locator(t('ade-sessions-new'))).toBeVisible();
  await filter.fill('reviewer');
  expect(await rowIds(page)).toEqual(['tk01', '9d10']);
  await filter.fill('zzzz');
  await expect(page.locator(t('ade-sessions-menu-empty'))).toHaveText('No matches');
  expect(await rowIds(page)).toEqual([]);
});

test('a task with fewer than 6 sessions has no filter', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await openSessions(page, 'T_cart');
  await page.locator(t('ade-sessions-menu-trigger')).click();
  await expect(page.locator(t('ade-sessions-menu-popover'))).toBeVisible();
  await expect(page.locator(t('ade-sessions-menu-filter'))).toHaveCount(0);
});

test('opening a stopped session reveals it checked and highlighted', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await emitOpenSession(page, { taskId: 'T_bill', sessionId: 'sp11' });
  await expect(page.locator(t('ade-sessions-menu-popover'))).toBeVisible();
  await expect(page.locator(rowOf('sp11'))).toHaveAttribute('data-selected', 'true');
  await expect(page.locator(rowOf('sp11'))).toHaveAttribute('data-highlighted', '');
});

test('the row menu opens by right-click and Shift+F10', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await openSessions(page, 'T_bill');
  const menuIds = async () =>
    Promise.all(
      (await page.locator('[data-testid^="menu-item-ade-session-"]').all()).map((e) =>
        e.getAttribute('data-testid'),
      ),
    );
  await page.locator(t('ade-sessions-menu-trigger')).click();
  await page.locator(rowOf('sp11')).click({ button: 'right' });
  expect(await menuIds()).toEqual([
    'menu-item-ade-session-takeover-menu',
    'menu-item-ade-session-copy-id',
  ]);
  await page.keyboard.press('Escape');
  await page.locator(t('ade-sessions-menu-trigger')).click();
  await page.locator(rowOf('tk01')).click({ button: 'right' });
  expect(await menuIds()).toEqual([
    'menu-item-ade-session-restart',
    'menu-item-ade-session-close',
    'menu-item-ade-session-copy-id',
  ]);
  await page.keyboard.press('Escape');
  await page.locator(t('ade-sessions-menu-trigger')).click();
  await page.locator(rowOf('rv01')).hover();
  await page.keyboard.press('Shift+F10');
  await expect(page.locator(t('menu-item-ade-session-takeover-menu'))).toBeVisible();
});

test('a running session that needs input flags the trigger until its tab is open', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch);
  await openSessions(page, 'T_bill');
  // A live event makes its session the most recent, which the strip opens by default: pin another.
  await page.locator(t('ade-session-tab-b1c2')).click();
  await emitAgentEvent(page, 'term-9d10', 'Notification');
  await expect(page.locator(t('ade-sessions-menu-attention'))).toBeVisible();
  await page.locator(t('ade-session-tab-9d10')).click();
  await expect(page.locator(t('ade-sessions-menu-attention'))).toHaveCount(0);
});

const toast = (page: UiPage) => page.locator('[data-sonner-toast]');
const closeChip = `${t('ade-op-status')}[data-op="closeSession"]`;

test('Close shows a chip on the strip tab and in the menu, and no toast even past 2 s', async ({
  relaunch,
}) => {
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskCloseSession, response: undefined, hold: true },
  ]);
  await openSessions(page, 'T_bill');
  await page.locator(t('ade-session-tab-tk01')).click({ button: 'right' });
  await page.locator(t('menu-item-ade-session-close')).click();
  await page.clock.install();
  await expect(page.locator(`${t('ade-session-tab-tk01')} ${closeChip}`)).toBeVisible();
  await page.locator(t('ade-sessions-menu-trigger')).click();
  await expect(page.locator(`${rowOf('tk01')} ${closeChip}`)).toBeVisible();
  await page.clock.runFor(TIMING.slowOp + 500);
  await expect(toast(page)).toHaveCount(0);
  control.release(IPC.adeTaskCloseSession);
  await expect(page.locator(closeChip)).toHaveCount(0);
  await expect(toast(page)).toHaveCount(0);
});

test('a refused Close toasts the error', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskCloseSession, error: { code: 'E_INTERNAL', message: 'session is busy' } },
  ]);
  await openSessions(page, 'T_bill');
  await page.locator(t('ade-session-tab-tk01')).click({ button: 'right' });
  await page.locator(t('menu-item-ade-session-close')).click();
  await expect(toast(page)).toContainText('session is busy');
});
