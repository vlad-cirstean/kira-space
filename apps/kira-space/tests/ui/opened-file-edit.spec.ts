import type { UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import { part } from '@workbench/testing/ui/driver/parts';
import { filesTest } from './fixtures';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';
import { emitWailsEvent } from './support/mockRuntime';
import type { ControlSnapshot } from './support/types';

// Same scenarios as flows/windowflow TestOpenedFileEdit and flows/appflow TestUnsavedClose: a loose
// file edits in place, saves through OpenedFilesService.Write and holds the window close.

interface Found {
  kind: string;
  text: string;
  stat: { hash: string };
}
const read = contract<Found>('opened-file-edit', 'OpenedFilesService.Read');
const saved = contract<{ hash: string }>('opened-file-edit', 'OpenedFilesService.Write');
const conflict = contract<{ code: string; message: string }>(
  'opened-file-edit',
  'OpenedFilesService.Write#conflict',
);
const sent = contract<{ path: string; text: string; baseHash: string }>(
  'opened-file-edit',
  'args:OpenedFilesService.Write',
);
const closing = contract<{ windowKey: string; count: number }>(
  'unsaved-close',
  'args:LifecycleService.SetUnsaved',
);
const closeArgs = contract<{ windowKey: string }>(
  'unsaved-close',
  'args:LifecycleService.CloseDiscarding',
);

const targets = contract<Array<{ path: string; repoId: string }>>(
  'opened-files',
  'OpenedFilesService.Pending',
);
const outside = targets.find((x) => x.repoId === '');
if (!outside) throw new Error('contract has no outside-repo target');
const FILE = outside.path;
const CHANGED = { ...read, text: '{"k": 9}\n', stat: { hash: 'c'.repeat(64) } };

const readSnap = (...responses: Found[]): ControlSnapshot[] =>
  responses.map((response) => ({
    channel: IPC.openedFilesRead,
    args: { path: FILE },
    response,
  }));
const writeSnap = (text: string, baseHash: string, result: { hash: string }): ControlSnapshot => ({
  channel: IPC.openedFilesWrite,
  args: { path: FILE, text, baseHash },
  response: result,
});
const boot = (...extra: ControlSnapshot[]): ControlSnapshot[] => [
  { channel: IPC.openedFilesIsFilesWindow, response: true },
  { channel: IPC.openedFilesPending, response: [outside] },
  { channel: IPC.lifecycleSetUnsaved },
  { channel: IPC.lifecycleCloseDiscarding },
  ...extra,
];

const t = (id: string) => `[data-testid="${id}"]`;
const lines = (page: UiPage) => page.locator(`${t('local-file-editor')} ${part('editor-lines')}`);
const tab = (page: UiPage) => page.locator('[data-testid="tab"][data-tab-kind="local-file"]');
type Log = { log(): { channel: string; args?: unknown }[] };
const writes = (control: Log) => calls(control, IPC.openedFilesWrite);
const counts = (control: Log) =>
  calls(control, IPC.lifecycleSetUnsaved).map((c) => (c.args as { count: number }).count);

// {"k": 1} becomes {"k": 2}, the text the contract's write carries: a click lands at the end.
async function editToTwo(page: UiPage): Promise<void> {
  await lines(page).click();
  for (let i = 0; i < 3; i++) await page.keyboard.press('Backspace');
  await page.keyboard.type('2}');
  await page.keyboard.press('Enter');
}

filesTest('contract: edit, save with the button and with the shortcut', async ({ relaunch }) => {
  const { window: page, control } = await relaunch({
    control: boot(
      ...readSnap(read),
      writeSnap(sent.text, read.stat.hash, saved),
      writeSnap(`${sent.text}x`, saved.hash, { hash: 'd'.repeat(64) }),
    ),
  });
  await expect(lines(page)).toContainText('"k": 1');
  await expect(page.locator(t('local-file-unsaved'))).toHaveCount(0);

  await editToTwo(page);
  await expect(page.locator(t('local-file-unsaved'))).toBeVisible();
  await expect(tab(page).locator(t('tab-badge'))).toBeVisible();
  await expect.poll(() => counts(control).at(-1)).toBe(1);

  await page.locator(t('local-file-save')).click();
  await expect(page.locator(t('local-file-unsaved'))).toHaveCount(0);
  await expect(tab(page).locator(t('tab-badge'))).toHaveCount(0);
  expect(writes(control)).toHaveLength(1);
  const first = writes(control)[0]?.args as Record<string, unknown>;
  expect(first).toEqual({ path: FILE, text: sent.text, baseHash: sent.baseHash });
  expect(Object.keys(first).sort()).toEqual(Object.keys(sent).sort());
  await expect.poll(() => counts(control).at(-1)).toBe(0);

  await lines(page).click();
  await page.keyboard.type('x');
  await expect(page.locator(t('local-file-unsaved'))).toBeVisible();
  await page.keyboard.press('Meta+s');
  await expect(page.locator(t('local-file-unsaved'))).toHaveCount(0);
  expect(writes(control)).toHaveLength(2);
  expect(writes(control)[1]?.args).toEqual({
    path: FILE,
    text: `${sent.text}x`,
    baseHash: saved.hash,
  });
});

filesTest('contract: a file changed on disk offers Refresh and Overwrite', async ({ relaunch }) => {
  const { window: page, control } = await relaunch({
    control: boot(
      ...readSnap(read, CHANGED),
      {
        channel: IPC.openedFilesWrite,
        args: { path: FILE, text: sent.text, baseHash: read.stat.hash },
        error: conflict,
      },
      writeSnap(sent.text, CHANGED.stat.hash, saved),
    ),
  });
  await expect(lines(page)).toContainText('"k": 1');
  await editToTwo(page);
  await page.locator(t('local-file-save')).click();

  await expect(page.locator(t('local-file-save-error'))).toBeVisible();
  await expect(page.locator(t('local-file-reload'))).toBeVisible();
  await page.locator(t('local-file-overwrite')).click();
  await expect(page.locator(t('local-file-save-error'))).toHaveCount(0);
  await expect(page.locator(t('local-file-unsaved'))).toHaveCount(0);
  expect(writes(control).at(-1)?.args).toMatchObject({ baseHash: CHANGED.stat.hash });
});

filesTest('closing a tab with unsaved edits asks to discard', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: boot(...readSnap(read)) });
  await expect(lines(page)).toContainText('"k": 1');
  await editToTwo(page);
  await tab(page).hover();
  await tab(page).locator(t('tab-close')).click();
  await page.locator(t('confirm-dialog-close')).click();
  await expect(tab(page)).toHaveCount(1);

  await tab(page).hover();
  await tab(page).locator(t('tab-close')).click();
  await page.locator(t('confirm-dialog-confirm')).click();
  await expect(tab(page)).toHaveCount(0);
});

filesTest('contract: a held window close asks to discard, then closes', async ({ relaunch }) => {
  const { window: page, control } = await relaunch({ control: boot(...readSnap(read)) });
  await expect(lines(page)).toContainText('"k": 1');
  await editToTwo(page);
  await expect.poll(() => counts(control).at(-1)).toBe(1);
  const set = calls(control, IPC.lifecycleSetUnsaved).at(-1)?.args as Record<string, unknown>;
  expect(Object.keys(set).sort()).toEqual(Object.keys(closing).sort());

  await emitWailsEvent(page, IPC.windowCloseHeld, null);
  await expect(page.locator(t('confirm-dialog-message'))).toContainText('unsaved');
  await page.locator(t('confirm-dialog-close')).click();
  expect(calls(control, IPC.lifecycleCloseDiscarding)).toHaveLength(0);

  await emitWailsEvent(page, IPC.windowCloseHeld, null);
  await page.locator(t('confirm-dialog-confirm')).click();
  await expect.poll(() => calls(control, IPC.lifecycleCloseDiscarding)).toHaveLength(1);
  const close = calls(control, IPC.lifecycleCloseDiscarding)[0]?.args as Record<string, unknown>;
  expect(Object.keys(close)).toEqual(Object.keys(closeArgs));
});
