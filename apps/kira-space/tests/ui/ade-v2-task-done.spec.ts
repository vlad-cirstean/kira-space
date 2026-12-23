import type { UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import { test } from './fixtures';
import { adeBoard, adeCard as card, menuItem as item, openPlan } from './support/adeV2';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';

// Mark done and Reopen. Backend half: adeflow TestTaskDoneFlag.

const menuOf = async (page: UiPage, id: string) =>
  page.locator(card(id)).click({ button: 'right', position: { x: 60, y: 30 } });

for (const c of [
  { done: true, label: 'Mark done', key: 'args:AdeTaskService.UpdateTask#done=true' },
  { done: false, label: 'Reopen', key: 'args:AdeTaskService.UpdateTask#done=false' },
]) {
  test(`contract: ${c.label} sends the backend patch`, async ({ relaunch }) => {
    const args = contract<{ patch: { done: boolean } }>('ade-task-status', c.key);
    const board = {
      channel: IPC.adeTaskBoard,
      response: adeBoard((b) => {
        for (const x of b.tasks) x.done = !c.done;
      }),
    };
    const { window: page, control } = await openPlan(relaunch, c.done ? [] : [board]);
    await menuOf(page, 'T_alerts');
    await expect(page.locator(item('ade-task-done'))).toHaveText(c.label);
    await page.locator(item('ade-task-done')).click();
    await expect.poll(() => calls(control, IPC.adeTaskUpdateTask)).toHaveLength(1);
    expect(calls(control, IPC.adeTaskUpdateTask)[0]?.args).toMatchObject({
      taskId: 'T_alerts',
      patch: { done: args.patch.done },
    });
  });
}
