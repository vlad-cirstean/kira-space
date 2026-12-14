import { ACTIVITY, ACTIVITY_LABEL, MAIN } from '../support/taskLayout';
import { expect, test } from './fixtures';
import { HEAD_AIM, openPlan, openTask } from './support/adeV2';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';

// The task and branch panels reopen on their last tab with the same picked session.

const t = (id: string) => `[data-testid="${id}"]`;
const head = (id: string) =>
  `[data-testid="ade-card"][data-task-id="${id}"] [data-testid="ade-card-head"]`;
const row = (id: string) => `[data-testid="ade-branch-row"][data-branch-id="${id}"]`;

test('each task reopens on the tab it was left on', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch);
  await page.locator(head('T_bill')).click({ position: HEAD_AIM });
  await page.locator(t('ade-panel-tab-sessions')).click();
  await page.locator(t('ade-session-tab-b1c2')).click();
  await expect(page.locator(t('ade-session-tab-b1c2'))).toHaveAttribute('data-selected', 'true');
  const boards = calls(control, IPC.adeTaskBoard).length;
  const sessions = calls(control, IPC.adeTaskSessions).length;

  await page.locator(head('T_notif')).click({ position: HEAD_AIM });
  await expect(page.locator(t('ade-main-tab'))).toBeVisible();
  await page.locator(t('ade-panel-tab-activity')).click();
  await expect(page.locator(t('ade-activity-tab'))).toBeVisible();

  await page.locator(head('T_bill')).click({ position: HEAD_AIM });
  await expect(page.locator(t('ade-sessions-tab'))).toBeVisible();
  await expect(page.locator(t('ade-session-tab-b1c2'))).toHaveAttribute('data-selected', 'true');

  await page.locator(head('T_notif')).click({ position: HEAD_AIM });
  await expect(page.locator(t('ade-activity-tab'))).toBeVisible();

  expect(calls(control, IPC.adeTaskBoard)).toHaveLength(boards);
  expect(calls(control, IPC.adeTaskSessions)).toHaveLength(sessions);
});

test('contract: Main holds the links, Activity holds notes, proof and timeline', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskTimeline, response: contract('ade-timeline', 'TaskTimeline') },
  ]);
  await openTask(page, 'T_alerts');
  const tops: number[] = [];
  for (const id of MAIN.desktop) {
    const box = page.locator(t(id));
    await expect(box).toBeVisible();
    tops.push((await box.boundingBox())?.y ?? -1);
  }
  expect(tops).toEqual([...tops].sort((a, b) => a - b));
  await expect(page.locator(t('ade-activity-tab'))).toHaveCount(0);

  await page.locator(t('ade-panel-tab-activity')).click();
  await expect(page.locator(t('ade-panel-tab-activity'))).toHaveText(ACTIVITY_LABEL);
  for (const id of ACTIVITY.desktop) await expect(page.locator(t(id))).toBeVisible();
  await expect(page.locator(`${t('ade-activity-tab')} ${t('ade-links')}`)).toHaveCount(0);
});

test('each branch reopens on the tab it was left on', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await page.locator(row('b_billdash')).click();
  await page.locator(t('ade-panel-tab-sessions')).click();
  await expect(page.locator(t('ade-sessions-tab'))).toBeVisible();

  await page.locator(row('b_search')).click();
  await expect(page.locator(t('ade-worktree-setup'))).toBeVisible();
  await expect(page.locator(t('ade-sessions-tab'))).toHaveCount(0);

  await page.locator(row('b_billdash')).click();
  await expect(page.locator(t('ade-sessions-tab'))).toBeVisible();

  await page.locator(t('ade-panel-back')).click();
  await expect(page.locator(t('ade-main-tab'))).toBeVisible();
});

test('tab counts show in a grey circle badge', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  const badge = (id: string) => page.locator(`${t(id)} [data-slot="badge"][data-variant="count"]`);
  await page.locator(head('T_bill')).click({ position: HEAD_AIM });
  const sessions = badge('ade-panel-tab-sessions');
  await expect(sessions).toHaveText('4');
  const box = await sessions.boundingBox();
  expect(Math.abs((box?.width ?? 0) - (box?.height ?? 1))).toBeLessThanOrEqual(1);
});
