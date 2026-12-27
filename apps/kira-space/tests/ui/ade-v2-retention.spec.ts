import { expect, type Relaunch, test, type UiPage } from './fixtures';
import { adeBoard, adeV2Control, openTask, padTasks } from './support/adeV2';
import { IPC } from './support/ipcChannels';

// Leaving ADE must free its component tree: a store whose setup ran inside AdeShell would pin the
// unmounted shell.

const TASKS = 20;

const modeTab = (page: UiPage, mode: string) =>
  page.locator(`[data-testid="mode-tab"][data-mode="${mode}"]`);

/** A board padded to `TASKS` tasks, opened. */
async function openPadded(relaunch: Relaunch) {
  const board = adeBoard((b) => {
    padTasks(b, TASKS);
  });
  const { window: page } = await relaunch({
    control: adeV2Control([{ channel: IPC.adeTaskBoard, response: board }]),
  });
  return { page, board };
}

// GPUI has no garbage collector to ask: the same claim is read from what is drawn.
test('leaving ADE releases its views and a return adds no duplicate tree', async ({ relaunch }) => {
  const { page, board } = await openPadded(relaunch);
  const shell = page.locator('[data-testid="ade-shell"]');
  const cards = page.locator('[data-testid="ade-card"]');
  const drawn = page.locator('[data-testid^="ade-"]');
  await expect(cards.first()).toBeVisible();
  await openTask(page, board.tasks[0].id);
  await expect(page.locator('[data-testid="ade-panel"]')).toBeVisible();
  const atTask = { cards: await cards.count(), all: await drawn.count() };

  for (let round = 0; round < 3; round++) {
    await modeTab(page, 'git').click();
    await expect(shell).toHaveCount(0);
    await expect(drawn).toHaveCount(0);
    await modeTab(page, 'ade').click();
    await expect(shell).toHaveCount(1);
    await expect(cards).toHaveCount(atTask.cards);
    await expect(drawn).toHaveCount(atTask.all);
  }
});
