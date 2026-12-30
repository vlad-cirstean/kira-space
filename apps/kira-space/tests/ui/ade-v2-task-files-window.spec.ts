import { codicon, expect, part, style, taskFilesWindowTest, test, type UiPage } from './fixtures';
import {
  adeFixture,
  BAND_RGB,
  FILES_BRANCH,
  FILES_TASK,
  menuItem as item,
  openFilesWindow,
  openPlan,
  openTask,
  taskFilesControl,
} from './support/adeV2';
import { t } from './support/capture';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';
import { expectTaskWindowTitleBar } from './support/taskWindowTitleBar';

// A task's Files window opened from the task panel header icon, and its boot state. Backend half:
// adeflow TestTaskFilesWindow.

const CONTROL_H = 22;

test('contract: the header icon opens the task Files window once', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskOpenFilesWindow, response: true },
  ]);
  await openTask(page, FILES_TASK);
  const icon = page.locator(t('ade-panel-files'));
  await expect(icon.locator(`${codicon('list-tree')}`)).toBeVisible();
  await expect(icon.locator(`${codicon('files')}`)).toHaveCount(0);
  await expect(icon).toHaveText('');
  await expect(icon).toHaveAccessibleName('Files');
  await expect(icon).toBeEnabled();
  const actions = page.locator(
    `${t('ade-panel-review')}, ${t('ade-panel-files')}, ${t('ade-panel-more')}`,
  );
  const order = await Promise.all((await actions.all()).map((e) => e.getAttribute('data-testid')));
  expect(order).toEqual(['ade-panel-review', 'ade-panel-files', 'ade-panel-more']);
  // The toolbar buttons share one component, variant and size.
  const review = page.locator(t('ade-panel-review'));
  for (const name of ['data-slot', 'data-variant', 'data-size']) {
    const value = await icon.getAttribute(name);
    expect(value).toBeTruthy();
    expect(await review.getAttribute(name)).toBe(value);
  }
  for (const button of [review, icon]) {
    expect((await button.boundingBox())?.height).toBeCloseTo(CONTROL_H, 0);
  }
  await expect(review).toHaveText('');
  await expect(review).toHaveAccessibleName('Review code');
  await icon.click();
  await expect.poll(() => calls(control, IPC.adeTaskOpenFilesWindow)).toHaveLength(1);
  const sent = calls(control, IPC.adeTaskOpenFilesWindow)[0]?.args;
  expect(sent).toEqual({ branchId: FILES_BRANCH });
  const want = contract<Record<string, string>>(
    'ade-task-files',
    'args:AdeTaskService.OpenFilesWindow',
  );
  expect(Object.keys(sent as object)).toEqual(Object.keys(want));
});

test('contract: a task with several rows asks which branch, then opens that row', async ({
  relaunch,
}) => {
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskOpenFilesWindow, response: true },
  ]);
  await openTask(page, 'T_bill');
  const icon = page.locator(t('ade-panel-files'));
  await icon.click();
  const picks = page.locator(`${t('context-menu')} [data-testid^="menu-item-ade-files-pick-"]`);
  const ids = await Promise.all(
    (await picks.all()).map(async (e) => ((await e.getAttribute('data-testid')) ?? '').slice(25)),
  );
  expect(ids.length).toBeGreaterThan(1);
  expect(calls(control, IPC.adeTaskOpenFilesWindow)).toHaveLength(0);
  const pick = ids[ids.length - 1] as string;
  await expect(page.locator(t(`menu-item-ade-files-pick-${pick}`))).toContainText(' · ');
  await page.locator(t(`menu-item-ade-files-pick-${pick}`)).click();
  await expect.poll(() => calls(control, IPC.adeTaskOpenFilesWindow)).toHaveLength(1);
  const sent = calls(control, IPC.adeTaskOpenFilesWindow)[0]?.args;
  expect(sent).toEqual({ branchId: pick });
  expect(Object.keys(sent as object)).toEqual(
    Object.keys(contract('ade-task-files', 'args:AdeTaskService.OpenFilesWindow')),
  );
});

test('a refused open shows the action error in the panel', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskOpenFilesWindow, error: { code: 'failed', message: 'no window' } },
  ]);
  await openTask(page, FILES_TASK);
  await page.locator(t('ade-panel-files')).click();
  await expect(page.locator(t('ade-panel-action-error'))).toContainText('no window');
});

test('a branch without a worktree keeps the button enabled; a task with no repo has none', async ({
  relaunch,
}) => {
  const board = adeFixture<{
    branches: { id: string; worktree: string }[];
    tasks: { id: string; branchIds: string[] }[];
  }>('board');
  for (const br of board.branches) if (br.id === 'b_cart') br.worktree = '';
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: board },
    { channel: IPC.adeTaskOpenFilesWindow, response: true },
  ]);
  await openTask(page, FILES_TASK);
  const icon = page.locator(t('ade-panel-files'));
  await expect(icon).toBeVisible();
  await expect(icon).toBeEnabled();
  await icon.click();
  await expect.poll(() => calls(control, IPC.adeTaskOpenFilesWindow)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskOpenFilesWindow)[0]?.args).toEqual({ branchId: FILES_BRANCH });
  // Repo rows without a branch still open the repo's main worktree.
  await openTask(page, 'T_alerts');
  await expect(page.locator(t('ade-panel-files'))).toBeEnabled();
});

test('a task with no repo row shows no Files button', async ({ relaunch }) => {
  const board = adeFixture<{ tasks: { id: string; branchIds: string[] }[] }>('board');
  for (const task of board.tasks) if (task.id === 'T_alerts') task.branchIds = [];
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: board },
  ]);
  await openTask(page, 'T_alerts');
  await expect(page.locator(t('ade-panel-files'))).toHaveCount(0);
});

async function moreMenuIds(page: UiPage): Promise<string[]> {
  await page.locator(t('ade-panel-more')).click();
  await expect(page.locator(t('context-menu'))).toBeVisible();
  const items = page.locator(`${t('context-menu')} [data-testid^="menu-item-"]`);
  return Promise.all(
    (await items.all()).map(async (e) => ((await e.getAttribute('data-testid')) ?? '').slice(10)),
  );
}

test('contract: the More menu reveals and opens the worktree', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch);
  await openTask(page, FILES_TASK);
  const launch = (await moreMenuIds(page)).filter((id) =>
    /^ade-task-(reveal|open-editor)$/.test(id),
  );
  expect(launch).toEqual(['ade-task-reveal', 'ade-task-open-editor']);
  await expect(page.locator(item('ade-task-reveal'))).toContainText('Reveal in file manager');
  for (const [id, channel, key] of [
    ['ade-task-reveal', IPC.adeTaskFileReveal, 'TaskFileReveal'],
    ['ade-task-open-editor', IPC.adeTaskFileOpenInEditor, 'TaskFileOpenInEditor'],
  ] as const) {
    if (!(await page.locator(item(id)).isVisible())) await moreMenuIds(page);
    await page.locator(item(id)).click();
    await expect.poll(() => calls(control, channel)).toHaveLength(1);
    const sent = calls(control, channel)[0]?.args;
    const want = contract<Record<string, string>>(
      'ade-task-files',
      `args:AdeTaskService.${key}#root`,
    );
    expect(sent).toEqual({ branchId: 'b_cart', path: '' });
    expect(Object.keys(sent as object)).toEqual(Object.keys(want));
  }
});

test('a task with several branches gets a submenu per launcher, one item per branch', async ({
  relaunch,
}) => {
  const { window: page, control } = await openPlan(relaunch);
  await openTask(page, 'T_bill');
  await page.locator(t('ade-panel-title')).click({ button: 'right' });
  await expect(page.locator(item('ade-task-open-editor'))).toBeVisible();
  await page.locator(item('ade-task-reveal')).click();
  await expect(page.locator(item('ade-task-reveal-b_meter'))).toBeVisible();
  await expect(page.locator(item('ade-task-reveal-b_bill'))).toBeVisible();
  // A jump from the trigger closes the submenu; a stepped move stays inside its grace area.
  const box = await page.locator(item('ade-task-reveal-b_bill')).boundingBox();
  if (!box) throw new Error('submenu item has no box');
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2, { steps: 8 });
  await page.locator(item('ade-task-reveal-b_bill')).click();
  await expect.poll(() => calls(control, IPC.adeTaskFileReveal)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskFileReveal)[0]?.args).toEqual({ branchId: 'b_bill', path: '' });
});

test('a refused reveal shows the action error in the panel', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskFileReveal, error: { code: 'E_NOT_FOUND', message: 'folder is gone' } },
  ]);
  await openTask(page, FILES_TASK);
  await moreMenuIds(page);
  await page.locator(item('ade-task-reveal')).click();
  await expect(page.locator(t('ade-panel-action-error'))).toContainText('folder is gone');
});

test('a build with no launchers leaves the More menu without reveal and editor', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskFilesLaunchers, response: { reveal: 'none', editor: false } },
  ]);
  await openTask(page, FILES_TASK);
  const ids = await moreMenuIds(page);
  expect(ids).toContain('ade-task-rename');
  expect(ids).not.toContain('ade-task-reveal');
  expect(ids).not.toContain('ade-task-open-editor');
});

taskFilesWindowTest(
  'contract: a window booted with the target shows its task and branch row',
  async ({ relaunch }) => {
    const target = contract<{ taskId: string; branchId: string }>('ade-task-files', 'window');
    expect(Object.keys(target).sort()).toEqual(['branchId', 'taskId']);
    const { window: page } = await openFilesWindow(relaunch);
    await expect(page.locator(t('ade-files-window-title'))).toHaveText(/\S/);
    await expect(page.locator(t('ade-files-body'))).toBeVisible();
    await expect(page.locator(t('ade-plan'))).toHaveCount(0);
    // The title bar sits on the task band; no colour line under it.
    const band = page.locator(t('ade-task-band'));
    expect(BAND_RGB).toContain(await style(band, 'background-color'));
    await expect(page.locator(part('title-drag'))).toHaveCSS(
      'background-color',
      'rgba(0, 0, 0, 0)',
    );
    await expect(page.locator(t('ade-task-line'))).toHaveCount(0);
  },
);

taskFilesWindowTest('the title bar follows the task window structure', async ({ relaunch }) => {
  const { window: page } = await openFilesWindow(relaunch);
  await expect(page.locator(t('ade-files-window-title'))).toHaveText(/\S/);
  await expectTaskWindowTitleBar(page, {
    kind: 'Files',
    icon: 'list-tree',
    banded: true,
    meta: false,
    actions: false,
  });
});

taskFilesWindowTest("an archived task's window shows the kind only", async ({ relaunch }) => {
  const { window: page } = await openFilesWindow(relaunch, taskFilesControl(), 'T_gone');
  await expect(page.locator(t('ade-files-window-gone'))).toBeVisible();
  await expect(page.locator(t('ade-files-window-title'))).toHaveCount(0);
  await expectTaskWindowTitleBar(page, {
    kind: 'Files',
    icon: 'list-tree',
    banded: false,
    meta: false,
    actions: false,
  });
});
