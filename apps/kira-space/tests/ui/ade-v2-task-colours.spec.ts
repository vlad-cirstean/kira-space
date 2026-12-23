import { hueOfSlot } from '@theme/colour';
import { expect } from '@workbench/testing/ui/driver/expect';
import { test } from './fixtures';
import { openPlan } from './support/adeV2';
import { t } from './support/capture';
import { contract } from './support/contract';
import { IPC } from './support/ipcChannels';

// Contract ade-task-colours. Backend half: adeflow TestTaskColorNoRepeat.

type Board = { tasks: { id: string; title: string; color: number }[] };
const board = (key: string) => contract<Board>('ade-task-colours', `AdeTaskService.Board#${key}`);

async function openLater(relaunch: Parameters<typeof openPlan>[0], key: string) {
  const app = await openPlan(relaunch, [{ channel: IPC.adeTaskBoard, response: board(key) }]);
  await app.window.locator(t('ade-tab-later')).click();
  await app.window.locator(t('ade-later')).waitFor();
  return app.window;
}

test('contract: restore, a restored task paints another colour than the live one', async ({
  relaunch,
}) => {
  const page = await openLater(relaunch, 'restore');
  const { tasks } = board('restore');
  const hues = tasks.map((task) => hueOfSlot(task.color));
  expect(new Set(hues).size).toBe(tasks.length);
  for (const task of tasks)
    await expect(page.locator(`${t('ade-shelf-row')}[data-task-id="${task.id}"]`)).toHaveAttribute(
      'data-hue',
      hueOfSlot(task.color),
    );
});

test('contract: spread, live tasks spread over ten hues within one of each other', async ({
  relaunch,
}) => {
  const page = await openLater(relaunch, 'spread');
  const { tasks } = board('spread');
  await expect(page.locator(t('ade-shelf-row'))).toHaveCount(tasks.length);
  const hues = await page
    .locator(t('ade-shelf-row'))
    .evaluateAll((rows) => rows.map((r) => r.getAttribute('data-hue') ?? ''));
  const counts = new Map<string, number>();
  for (const h of hues) counts.set(h, (counts.get(h) ?? 0) + 1);
  expect(counts.size).toBe(10);
  expect(Math.max(...counts.values()) - Math.min(...counts.values())).toBeLessThanOrEqual(1);
  expect([...hues].sort()).toEqual(tasks.map((task) => hueOfSlot(task.color)).sort());
});
