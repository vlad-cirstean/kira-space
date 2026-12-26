import { cdpSession, expect, type Relaunch, test, type UiPage, webEval } from './fixtures';
import { adeBoard, adeV2Control, openTask, padTasks } from './support/adeV2';
import { IPC } from './support/ipcChannels';

// Leaving ADE must free its component tree: a store whose setup ran inside AdeShell would pin the
// unmounted shell.

const TASKS = 20;
// Tolerance: a tenth of the 8098 nodes a duplicated tree held.
const TOLERANCE = 810;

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

test('leaving ADE collects the shell and a return adds no duplicate tree', { tag: '@web' }, async ({
  relaunch,
}) => {
  const { page, board } = await openPadded(relaunch);
  await expect(page.locator('[data-testid="ade-card"]').first()).toBeVisible();
  const cdp = await cdpSession(page);
  const collect = async (): Promise<void> => {
    await cdp.send('HeapProfiler.collectGarbage');
    await cdp.send('HeapProfiler.collectGarbage');
  };
  const nodes = async (): Promise<number> => {
    await collect();
    return (await cdp.send('Memory.getDOMCounters')).nodes;
  };

  await openTask(page, board.tasks[0].id);
  await expect(page.locator('[data-testid="ade-shell"]')).toBeVisible();
  // The open task panel is restored on return, so the baseline holds it.
  const atTask = await nodes();
  await webEval(page, () => {
    (window as unknown as { __adeShellRef: WeakRef<Element> }).__adeShellRef = new WeakRef(
      document.querySelector('[data-testid="ade-shell"]') as Element,
    );
  });

  await modeTab(page, 'git').click();
  await expect(page.locator('[data-testid="ade-shell"]')).toHaveCount(0);
  await collect();
  const collected = await webEval(
    page,
    () =>
      (window as unknown as { __adeShellRef: WeakRef<Element> }).__adeShellRef.deref() ===
      undefined,
  );
  expect(collected).toBe(true);

  await modeTab(page, 'ade').click();
  await expect(page.locator('[data-testid="ade-card"]').first()).toBeVisible();
  const atBack = await nodes();
  console.log(`RETENTION nodes task=${atTask} back=${atBack} delta=${atBack - atTask}`);
  expect(atBack - atTask).toBeLessThanOrEqual(TOLERANCE);
});

// GPUI has no garbage collector to ask: the same claim is read from what is drawn.
test('leaving ADE releases its views and a return adds no duplicate tree @desktop', async ({
  relaunch,
}) => {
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
