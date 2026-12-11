import { TASK_HUES } from '@theme/colour';
import { expect, studioTest as test } from '../fixtures';
import { adeFixture, bandOfTask, FILES_TASK, hueBand } from '../support/adeV2';
import { contract } from '../support/contract';
import { IPC } from '../support/ipcChannels';
import { emitWailsEvent } from '../support/mockRuntime';
import { openProofWindow, SESSION_ID, session } from './support/proof';

// The proof window title wears its task's colour like the Files window. The band joins two
// contracted reads, ProofService.Session (taskId) and AdeTaskService.Board (tasks[].color), so no
// backend half exists. Dark is the only theme.

const t = (id: string) => `[data-testid="${id}"]`;

interface Board {
  tasks: { id: string; color: number }[];
}

const taskControl = (taskId: string) => [
  { channel: IPC.proofWindowTarget, response: { sessionId: SESSION_ID } },
  { channel: IPC.proofSession, response: { ...session(), taskId } },
  { channel: IPC.adeTaskBoard, response: adeFixture('board') },
];

test('the proof window title sits on its task band', async ({ relaunch, uiServer }) => {
  expect(Object.keys(contract('proof', 'ProofService.Session'))).toContain('taskId');
  const { window: page } = await relaunch({ control: taskControl(FILES_TASK) });
  await openProofWindow(page, uiServer.url);
  const band = page.locator(t('ade-task-band'));
  await expect(band.locator(t('proof-header'))).toBeVisible();
  await expect(band).toHaveCSS('background-color', bandOfTask(FILES_TASK).rest);
  await expect(band.locator('.wails-drag')).toHaveCSS('background-color', 'rgba(0, 0, 0, 0)');
});

test('a recolour repaints the band', async ({ relaunch, uiServer }) => {
  const { window: page, control } = await relaunch({ control: taskControl(FILES_TASK) });
  await openProofWindow(page, uiServer.url);
  const band = page.locator(t('ade-task-band'));
  await expect(band).toHaveCSS('background-color', bandOfTask(FILES_TASK).rest);

  const board = adeFixture<Board>('board');
  const task = board.tasks.find((x) => x.id === FILES_TASK);
  if (!task) throw new Error('fixture task missing');
  const next = (task.color + 1) % 10;
  task.color = next;
  control.respond(IPC.adeTaskBoard, board);
  await emitWailsEvent(page, IPC.adeTaskBoardChanged, { taskIds: [FILES_TASK] });
  await expect(band).toHaveCSS('background-color', hueBand(TASK_HUES[next] as string).rest);
});

test('a task missing from the board shows a plain title bar', async ({ relaunch, uiServer }) => {
  const { window: page } = await relaunch({ control: taskControl('T_gone') });
  await openProofWindow(page, uiServer.url);
  await expect(page.locator(t('proof-header'))).toBeVisible();
  await expect(page.locator(t('ade-task-band'))).toHaveCount(0);
});
