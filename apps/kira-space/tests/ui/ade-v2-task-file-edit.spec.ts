import { expect, part, taskFilesWindowTest as test, type UiPage, windowEvent } from './fixtures';
import {
  adeBoardSnapshot,
  FILES_BRANCH,
  FILES_TASK,
  openFilesWindow,
  openTaskFile,
  taskFilesControl,
} from './support/adeV2';
import { t } from './support/capture';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';
import { emitWailsEvent } from './support/mockRuntime';
import type { ControlSnapshot } from './support/types';

// Same scenario as flows/adeflow TestTaskFileEdit: the task Files viewer edits a worktree file and
// saves through AdeTaskService.TaskFileWrite; a host task stays read only.

interface Found {
  kind: string;
  text: string;
  stat: { hash: string; size: number };
}
const read = contract<Found>('ade-task-files', 'read');
const saved = contract<{ hash: string }>('ade-task-file-edit', 'AdeTaskService.TaskFileWrite');
const conflict = contract<{ code: string; message: string }>(
  'ade-task-file-edit',
  'AdeTaskService.TaskFileWrite#conflict',
);
const shape = contract<Record<string, string>>(
  'ade-task-file-edit',
  'args:AdeTaskService.TaskFileWrite',
);

const FILE = 'README.md';
const OTHER = 'base.txt';
const EDITED = `${read.text}x`;
const CHANGED: Found = {
  ...read,
  text: 'changed on disk\n',
  stat: { hash: 'c'.repeat(64), size: 16 },
};

const lines = (page: UiPage) => page.locator(`${t('ade-files-viewer')} ${part('editor-lines')}`);
const writes = (control: { log(): { channel: string; args?: unknown }[] }) =>
  calls(control, IPC.adeTaskFileWrite);

const readSnap = (...responses: Found[]): ControlSnapshot[] =>
  responses.map((response) => ({
    channel: IPC.adeTaskFileRead,
    args: { branchId: FILES_BRANCH, path: FILE },
    response,
  }));
const writeSnap = (text: string, baseHash: string, result: { hash: string }): ControlSnapshot => ({
  channel: IPC.adeTaskFileWrite,
  args: { branchId: FILES_BRANCH, path: FILE, text, baseHash },
  response: result,
});
const otherSnap: ControlSnapshot = {
  channel: IPC.adeTaskFileRead,
  args: { branchId: FILES_BRANCH, path: OTHER },
  response: {
    kind: 'found',
    text: 'other file\n',
    bytes: 11,
    limitBytes: 8388608,
    language: 'plaintext',
  },
};

async function typeAtEnd(page: UiPage, text: string): Promise<void> {
  await lines(page).click();
  await page.keyboard.type(text);
}

test('contract: edit and save with the button and with the shortcut', async ({ relaunch }) => {
  const { window: page, control } = await openFilesWindow(
    relaunch,
    taskFilesControl([
      ...readSnap(read),
      writeSnap(EDITED, read.stat.hash, saved),
      writeSnap(`${EDITED}y`, saved.hash, { hash: 'd'.repeat(64) }),
    ]),
  );
  await openTaskFile(page, FILE);
  await expect(lines(page)).toContainText('the needle is here');
  await expect(page.locator(t('ade-files-unsaved'))).toHaveCount(0);

  await typeAtEnd(page, 'x');
  await expect(page.locator(t('ade-files-unsaved'))).toBeVisible();
  await page.locator(t('ade-files-save')).click();
  await expect(page.locator(t('ade-files-unsaved'))).toHaveCount(0);
  expect(writes(control)).toHaveLength(1);
  const first = writes(control)[0]?.args as Record<string, unknown>;
  expect(first).toEqual({
    branchId: FILES_BRANCH,
    path: FILE,
    text: EDITED,
    baseHash: read.stat.hash,
  });
  expect(Object.keys(first).sort()).toEqual(Object.keys(shape).sort());

  await typeAtEnd(page, 'y');
  await expect(page.locator(t('ade-files-unsaved'))).toBeVisible();
  await page.keyboard.press('Meta+s');
  await expect(page.locator(t('ade-files-unsaved'))).toHaveCount(0);
  expect(writes(control)).toHaveLength(2);
  expect(writes(control)[1]?.args).toMatchObject({ text: `${EDITED}y`, baseHash: saved.hash });
});

test('contract: a file changed on disk offers Refresh and Overwrite', async ({ relaunch }) => {
  const { window: page, control } = await openFilesWindow(
    relaunch,
    taskFilesControl([
      ...readSnap(read, CHANGED),
      {
        channel: IPC.adeTaskFileWrite,
        args: { branchId: FILES_BRANCH, path: FILE, text: EDITED, baseHash: read.stat.hash },
        error: conflict,
      },
      writeSnap(EDITED, CHANGED.stat.hash, saved),
    ]),
  );
  await openTaskFile(page, FILE);
  await expect(lines(page)).toContainText('the needle is here');
  await typeAtEnd(page, 'x');
  await page.locator(t('ade-files-save')).click();

  await expect(page.locator(t('ade-files-save-error'))).toBeVisible();
  await expect(page.locator(t('ade-files-reload'))).toBeVisible();
  await page.locator(t('ade-files-overwrite')).click();
  await expect(page.locator(t('ade-files-save-error'))).toHaveCount(0);
  await expect(page.locator(t('ade-files-unsaved'))).toHaveCount(0);
  expect(writes(control).at(-1)?.args).toMatchObject({ baseHash: CHANGED.stat.hash });
});

test('unsaved edits are reported, and a held window close asks to discard them', async ({
  relaunch,
}) => {
  const { window: page, control } = await openFilesWindow(
    relaunch,
    taskFilesControl(readSnap(read)),
  );
  await openTaskFile(page, FILE);
  await expect(lines(page)).toContainText('the needle is here');
  await typeAtEnd(page, 'x');
  await expect
    .poll(() => calls(control, IPC.lifecycleSetUnsaved).at(-1)?.args)
    .toMatchObject({ count: 1 });
  await emitWailsEvent(page, IPC.windowCloseHeld, null);
  await expect(page.locator(t('confirm-dialog-message'))).toContainText('unsaved');
  await page.locator(t('confirm-dialog-confirm')).click();
  await expect.poll(() => calls(control, IPC.lifecycleCloseDiscarding)).toHaveLength(1);
  await expect(page.locator(t('ade-files-unsaved'))).toHaveCount(0);
});

test('opening another file with unsaved edits asks; Cancel keeps the draft', async ({
  relaunch,
}) => {
  const { window: page } = await openFilesWindow(
    relaunch,
    taskFilesControl([...readSnap(read), otherSnap]),
  );
  await openTaskFile(page, FILE);
  await expect(lines(page)).toContainText('the needle is here');
  await typeAtEnd(page, 'x');
  await expect(page.locator(t('ade-files-unsaved'))).toBeVisible();

  await page.locator(`[data-testid="ade-files-row"][data-path="${OTHER}"]`).click();
  await page.locator(t('confirm-dialog-close')).click();
  await expect(page.locator(`${t('ade-files-viewer')}[data-path="${FILE}"]`)).toBeVisible();
  await expect(lines(page)).toContainText('x');
  await expect(page.locator(t('ade-files-unsaved'))).toBeVisible();

  await page.locator(`[data-testid="ade-files-row"][data-path="${OTHER}"]`).click();
  await page.locator(t('confirm-dialog-confirm')).click();
  await expect(page.locator(`${t('ade-files-viewer')}[data-path="${OTHER}"]`)).toBeVisible();
  await expect(lines(page)).toContainText('other file');
  await expect(page.locator(t('ade-files-unsaved'))).toHaveCount(0);
});

test('a focus refetch with a new hash while dirty shows the conflict strip', async ({
  relaunch,
}) => {
  const { window: page, control } = await openFilesWindow(
    relaunch,
    taskFilesControl(readSnap(read)),
  );
  await openTaskFile(page, FILE);
  await expect(lines(page)).toContainText('the needle is here');
  await typeAtEnd(page, 'x');
  control.respond(IPC.adeTaskFileRead, CHANGED);
  await windowEvent(page, 'visibilitychange');
  await expect(page.locator(t('ade-files-save-error'))).toBeVisible();
  await expect(lines(page)).toContainText('x');
});

test('a host task opens its files read only', async ({ relaunch }) => {
  const { window: page, control } = await openFilesWindow(
    relaunch,
    taskFilesControl([
      ...readSnap(read),
      adeBoardSnapshot((b) => {
        const task = b.tasks.find((x) => x.id === FILES_TASK);
        if (task) task.hostId = 'h1';
      }),
    ]),
  );
  // The panes read this computer's copy, and say so.
  await expect(page.locator(t('host-pane-notice'))).toBeVisible();
  await openTaskFile(page, FILE);
  await expect(lines(page)).toContainText('the needle is here');
  await typeAtEnd(page, 'x');
  await expect(page.locator(t('ade-files-unsaved'))).toHaveCount(0);
  await expect(lines(page)).not.toContainText('needle is herex');
  expect(writes(control)).toHaveLength(0);
});
