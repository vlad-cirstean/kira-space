import { settle } from '@workbench/testing/ui/driver/ops';
import { expect, test } from '../../ui/fixtures';
import { adeV2Control, openPlan, openTask } from '../../ui/support/adeV2';
import { IPC } from '../../ui/support/ipcChannels';
import { emitEvent } from '../../ui/support/mockRuntime';
import { pushBoard } from '../support/adePush';
import { stats, timed } from './timing';

// Bound calls per action, at most what the web app made.
test('ade bound calls per action', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch);
  const quiet = () => settle(page, 'the calls of the action are made', 500);
  await quiet();
  const counted = (action: string, from: number, most: number): void => {
    const calls = control.log().slice(from);
    console.log(
      `BENCH ade-calls ${action} total=${calls.length} ${calls.map((c) => c.channel.replace('kira:', '')).join(' ')}`,
    );
    expect.soft(calls.length, action).toBeLessThanOrEqual(most);
  };
  counted('board-open', 0, 55);
  const act = async (action: string, most: number, run: () => Promise<unknown>) => {
    const from = control.log().length;
    await run();
    await quiet();
    counted(action, from, most);
  };
  // One more than the web app: the shown session's terminal is claimed and resized on open.
  await act('task-open', 6, () => openTask(page, 'T_alerts'));
  await act('task-switch', 5, () => openTask(page, 'T_cart'));
  await act('task-switch-back', 5, () => openTask(page, 'T_alerts'));
  await act('panel-tab-activity', 3, () => page.click('[data-testid="ade-panel-tab-activity"]'));
});

const PUSHES = 15;

// One board push until the changed title is drawn. Prints and asserts no time, as the web probe
// does: the test platform draws after every effect flush, a real window once a frame.
for (const tasks of [20, 200]) {
  test(`ade push: ${tasks} tasks`, async ({ relaunch }) => {
    const make = (tag: string) => pushBoard(tasks, tag);
    const { window: page, control } = await relaunch({
      control: adeV2Control([{ channel: IPC.adeTaskBoard, response: make('push0') }]),
    });
    const changed = page.locator('[data-testid="ade-card"]', { hasText: /push\d+/ });
    await expect(changed.first()).toBeVisible();
    const times: number[] = [];
    for (let i = 1; i <= PUSHES; i++) {
      control.respond(IPC.adeTaskBoard, make(`push${i}`));
      const shown = page.locator('[data-testid="ade-card"]', { hasText: `push${i}` });
      times.push(
        await timed(async () => {
          await emitEvent(page, IPC.adeTaskBoardChanged, null);
          await expect(shown.first()).toBeVisible();
        }),
      );
    }
    stats(`ade-push-${tasks}`, times);
  });
}
