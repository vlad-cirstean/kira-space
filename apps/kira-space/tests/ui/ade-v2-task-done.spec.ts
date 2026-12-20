import type { Page } from '@playwright/test';
import { expect, test } from './fixtures';
import { adeBoard, adeCard as card, menuItem as item, openPlan } from './support/adeV2';
import { t } from './support/capture';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';

// Mark done and Reopen. Backend half: adeflow TestTaskDoneFlag.

const menuOf = async (page: Page, id: string) =>
  page.locator(card(id)).click({ button: 'right', position: { x: 60, y: 30 } });

test('contract: Mark done sends the backend patch', async ({ relaunch }) => {
  const args = contract<{ patch: { done: boolean } }>(
    'ade-task-status',
    'args:AdeTaskService.UpdateTask#done=true',
  );
  const { window: page, control } = await openPlan(relaunch);
  await menuOf(page, 'T_alerts');
  await expect(page.locator(item('ade-task-done'))).toHaveText('Mark done');
  await page.locator(item('ade-task-done')).click();
  await expect.poll(() => calls(control, IPC.adeTaskUpdateTask)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskUpdateTask)[0]?.args).toMatchObject({
    taskId: 'T_alerts',
    patch: { done: args.patch.done },
  });
});

test('contract: Reopen sends the backend patch on a done task', async ({ relaunch }) => {
  const args = contract<{ patch: { done: boolean } }>(
    'ade-task-status',
    'args:AdeTaskService.UpdateTask#done=false',
  );
  const { window: page, control } = await openPlan(relaunch, [
    {
      channel: IPC.adeTaskBoard,
      response: adeBoard((b) => {
        for (const x of b.tasks) x.done = true;
      }),
    },
  ]);
  await menuOf(page, 'T_alerts');
  await expect(page.locator(item('ade-task-done'))).toHaveText('Reopen');
  await page.locator(item('ade-task-done')).click();
  await expect.poll(() => calls(control, IPC.adeTaskUpdateTask)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskUpdateTask)[0]?.args).toMatchObject({
    taskId: 'T_alerts',
    patch: { done: args.patch.done },
  });
});
