import { codeEditorText } from '@workbench/testing/ui/codeEditor';
import { otherDriver } from '@workbench/testing/ui/driver/web';
import {
  expect,
  filesTest,
  type KiraApp,
  part,
  type RelaunchOptions,
  settle,
  test,
  type UiPage,
} from './fixtures';
import { contract } from './support/contract';
import { openedRepo, repoOpenOk } from './support/gitStreamMock';
import { IPC } from './support/ipcChannels';
import { filesWindowControl, openMoreFiles } from './support/repoFiles';
import { repoTab } from './support/repoRows';
import type { ControlSnapshot } from './support/types';

// Same scenario as flows/repoflow TestEditFile: fixtures from contract repo-file-edit.

interface EditContent {
  kind: string;
  text: string;
  hash: string;
  language: string;
}
const base = contract<EditContent>('repo-file-edit', 'CodeWorkspaceService.ReadFileForEdit');
const saved = contract<{ hash: string }>('repo-file-edit', 'CodeWorkspaceService.WriteFile');
const conflict = contract<{ code: string; message: string }>(
  'repo-file-edit',
  'CodeWorkspaceService.WriteFile#conflict',
);

const REPO = {
  id: 'repo-1',
  name: 'demo-repo',
  root: '/tmp/demo-repo',
  repoId: '/tmp/demo-repo',
  sortOrder: 1,
  color: 'none',
  createdAt: '2026-01-01T00:00:00.000Z',
  hidden: false,
};
const FILE = 'a.ts';
const CHANGED = { ...base, text: 'package other\n', hash: 'c'.repeat(64) };

const readSnap = (text: string): ControlSnapshot => ({
  channel: IPC.codeWorkspaceReadFile,
  args: { id: REPO.id, path: FILE },
  response: {
    kind: 'found',
    text,
    bytes: text.length,
    limitBytes: 8 * 1024 * 1024,
    language: 'go',
  },
});
const editSnap = (...responses: EditContent[]): ControlSnapshot[] =>
  responses.map((response) => ({
    channel: IPC.codeWorkspaceReadFileForEdit,
    args: { id: REPO.id, path: FILE },
    response,
  }));
const writeSnap = (text: string, baseHash: string, result: { hash: string }): ControlSnapshot => ({
  channel: IPC.codeWorkspaceWriteFile,
  args: { id: REPO.id, path: FILE, text, baseHash },
  response: result,
});

const OTHER = 'other.ts';
const SETUP: ControlSnapshot[] = [
  readSnap(base.text),
  {
    channel: IPC.codeWorkspaceReadFile,
    args: { id: REPO.id, path: OTHER },
    response: {
      kind: 'found',
      text: 'export const other = 1;\n',
      bytes: 24,
      limitBytes: 8 * 1024 * 1024,
      language: 'typescript',
    },
  },
];

async function openFile(
  relaunch: (o?: RelaunchOptions) => Promise<KiraApp>,
  control: ControlSnapshot[],
) {
  const app = await relaunch({
    control: filesWindowControl(REPO, [FILE], [...SETUP, ...control]),
    gitStream: openedRepo(REPO),
  });
  await expect(lines(app.window)).toContainText('package main');
  return app;
}

type ControlLog = { log(): { channel: string; args: unknown }[] };
const lines = (page: UiPage) =>
  page.locator(`[data-testid="repo-file-editor"] ${part('editor-lines')}`);
const writes = (control: ControlLog) =>
  control.log().filter((e) => e.channel === IPC.codeWorkspaceWriteFile);

async function startEditing(page: UiPage): Promise<void> {
  await page.locator('[data-testid="repo-file-edit"]').click();
  await expect(page.locator('[data-testid="repo-file-done"]')).toBeVisible();
  await page.locator(`[data-testid="repo-file-editor"] ${part('editor-lines')}`).click();
  await page.keyboard.press('ControlOrMeta+End');
}

filesTest('contract: edit and save with the shortcut and the button', async ({ relaunch }) => {
  const { window: page, control } = await openFile(relaunch, [
    ...editSnap(base),
    writeSnap(`${base.text}x`, base.hash, saved),
    writeSnap(`${base.text}xy`, saved.hash, { hash: 'd'.repeat(64) }),
  ]);
  await page.locator(`[data-testid="repo-file-editor"] ${part('editor-lines')}`).click();
  await page.keyboard.type('z');
  await expect(lines(page)).not.toContainText('z');

  await startEditing(page);
  await page.keyboard.type('x');
  await expect(page.locator('[data-testid="repo-file-modified"]')).toBeVisible();
  await expect(repoTab(page, 'repo-file').locator('[data-testid="tab-badge"]')).toBeVisible();

  await page.keyboard.press('Meta+s');
  await expect(page.locator('[data-testid="repo-file-modified"]')).toHaveCount(0);
  expect(writes(control)).toHaveLength(1);
  expect(writes(control)[0]?.args).toEqual({
    id: REPO.id,
    path: FILE,
    text: `${base.text}x`,
    baseHash: base.hash,
  });
  await expect(repoTab(page, 'repo-file').locator('[data-testid="tab-badge"]')).toHaveCount(0);

  await page.keyboard.type('y');
  await page.locator('[data-testid="repo-file-save"]').click();
  await expect(page.locator('[data-testid="repo-file-modified"]')).toHaveCount(0);
  expect(writes(control)).toHaveLength(2);

  await page.locator('[data-testid="repo-file-done"]').click();
  await expect(page.locator('[data-testid="repo-file-edit"]')).toBeVisible();
});

filesTest('contract: a file changed on disk offers Refresh and Overwrite', async ({ relaunch }) => {
  const { window: page, control } = await openFile(relaunch, [
    ...editSnap(base, CHANGED),
    {
      channel: IPC.codeWorkspaceWriteFile,
      args: { id: REPO.id, path: FILE, text: `${base.text}x`, baseHash: base.hash },
      error: conflict,
    },
    writeSnap(`${base.text}x`, CHANGED.hash, saved),
  ]);
  await startEditing(page);
  await page.keyboard.type('x');
  await page.locator('[data-testid="repo-file-save"]').click();

  await expect(page.locator('[data-testid="repo-file-save-error"]')).toBeVisible();
  await page.locator('[data-testid="repo-file-overwrite"]').click();
  await expect(page.locator('[data-testid="repo-file-save-error"]')).toHaveCount(0);
  await expect(page.locator('[data-testid="repo-file-modified"]')).toHaveCount(0);
  expect(writes(control).at(-1)?.args).toMatchObject({ baseHash: CHANGED.hash });
});

filesTest('Edit starts from the text on disk, not the one shown', async ({ relaunch }) => {
  const { window: page, control } = await openFile(relaunch, [
    ...editSnap(CHANGED),
    writeSnap(`${CHANGED.text}x`, CHANGED.hash, saved),
  ]);
  await startEditing(page);
  await expect(lines(page)).toContainText('package other');
  await page.keyboard.type('x');
  await page.locator('[data-testid="repo-file-save"]').click();
  await expect(page.locator('[data-testid="repo-file-modified"]')).toHaveCount(0);
  expect(writes(control).at(-1)?.args).toMatchObject({
    text: `${CHANGED.text}x`,
    baseHash: CHANGED.hash,
  });
});

filesTest('closing a tab with unsaved edits asks to discard', async ({ relaunch }) => {
  const { window: page } = await openFile(relaunch, editSnap(base));
  await startEditing(page);
  await page.keyboard.type('x');
  const tab = repoTab(page, 'repo-file');
  await tab.hover();
  await tab.locator('[data-testid="tab-close"]').click();
  await page.locator('[data-testid="confirm-dialog-close"]').click();
  await expect(tab).toHaveCount(1);

  await tab.hover();
  await tab.locator('[data-testid="tab-close"]').click();
  await page.locator('[data-testid="confirm-dialog-confirm"]').click();
  await expect(repoTab(page, 'repo-file')).toHaveCount(0);
});

filesTest(
  'Done with unsaved edits asks to discard and returns to the disk text',
  async ({ relaunch }) => {
    const { window: page } = await openFile(relaunch, editSnap(base));
    await startEditing(page);
    await page.keyboard.type('x');
    await page.locator('[data-testid="repo-file-done"]').click();
    await page.locator('[data-testid="confirm-dialog-confirm"]').click();
    await expect(page.locator('[data-testid="repo-file-edit"]')).toBeVisible();
    await expect(lines(page)).not.toContainText('x');
    await expect(lines(page)).toContainText('package main');
  },
);

filesTest('a tab switch keeps the draft and the dirty state', async ({ relaunch }) => {
  const { window: page, control } = await openFile(relaunch, editSnap(base));
  await startEditing(page);
  await page.keyboard.type('x');
  await openMoreFiles(page, control, REPO, [OTHER]);
  await expect(lines(page)).toContainText('export const other');
  await repoTab(page, 'repo-file').first().click();
  await expect(lines(page)).toContainText('x');
  await expect(page.locator('[data-testid="repo-file-modified"]')).toBeVisible();
  await expect(page.locator('[data-testid="repo-file-save"]')).toBeEnabled();
});

filesTest('no suggestions appear while editing', async ({ relaunch }) => {
  const { window: page } = await openFile(relaunch, editSnap(base));
  await startEditing(page);
  await page.keyboard.type('pack');
  await page.keyboard.press('Control+Space');
  // Absence of a suggest popup: no event to await.
  await settle(page, 'a popup would open on a debounce; nothing signals that it never does', 300);
  await expect(page.locator(part('suggest-widget')).filter({ visible: true })).toHaveCount(0);
});

filesTest('a file that is not UTF-8 text stays read only', async ({ relaunch }) => {
  const { window: page } = await openFile(
    relaunch,
    editSnap({ kind: 'notUtf8', text: '', hash: '', language: 'plaintext' }),
  );
  await page.locator('[data-testid="repo-file-edit"]').click();
  await expect(page.locator('[data-testid="repo-file-edit-error"]')).toBeVisible();
  await expect(page.locator('[data-testid="repo-file-edit"]')).toBeVisible();
  await page.locator(`[data-testid="repo-file-editor"] ${part('editor-lines')}`).click();
  await page.keyboard.type('z');
  await expect(lines(page)).not.toContainText('z');
});

test('a revision-pinned tab has no Edit button', async ({ relaunch }) => {
  const REV = 'b'.repeat(40);
  const { window: page } = await relaunch({
    control: [
      { channel: IPC.codeWorkspaceListRepos, response: [REPO] },
      {
        channel: IPC.tabsList,
        response: [
          {
            id: 'restored-repo-graph',
            kind: 'repo-graph',
            connectionId: null,
            path: '',
            order: 0,
            active: false,
            workspaceId: REPO.id,
            state: { viewState: null, reviewSession: null },
          },
          {
            id: 'restored-repo-file-rev',
            kind: 'repo-file',
            connectionId: null,
            path: FILE,
            order: 1,
            active: true,
            workspaceId: REPO.id,
            state: { revealLine: null, markdownReading: false, rev: REV },
          },
        ],
      },
    ],
    gitStream: {
      repoId: REPO.repoId,
      extraResults: {
        'repo.open': repoOpenOk(REPO),
        'file.read': { kind: 'found', content: 'export const a = 1;\n' },
      },
    },
  });
  await expect(lines(page)).toContainText('export const a = 1;');
  await expect(page.locator('[data-testid="repo-file-edit"]')).toHaveCount(0);
});

filesTest('a local file has no Edit button', async ({ relaunch }) => {
  const pending = contract<Array<{ path: string; repoId: string }>>(
    'opened-files',
    'OpenedFilesService.Pending',
  );
  const outside = pending.find((t) => t.repoId === '');
  if (!outside) throw new Error('contract has no outside-repo target');
  const { window: page } = await relaunch({
    control: [
      { channel: IPC.openedFilesIsFilesWindow, response: true },
      { channel: IPC.openedFilesPending, response: [outside] },
      {
        channel: IPC.openedFilesRead,
        args: { path: outside.path },
        response: contract('opened-files', 'OpenedFilesService.Read'),
      },
    ],
  });
  await expect(page.locator('[data-testid="local-file-editor"]')).toBeVisible();
  await expect(page.locator('[data-testid="repo-file-edit"]')).toHaveCount(0);
});

const editorText = (page: UiPage) =>
  codeEditorText(page.locator('[data-testid="repo-file-editor"]'));
// The web pages report macOS, so Monaco takes Cmd there; GPUI takes the host's modifier.
const mod = (page: UiPage) => (otherDriver(page) ? 'ControlOrMeta' : 'Meta');
const replaceChord = (page: UiPage) =>
  otherDriver(page) && process.platform !== 'darwin' ? 'Control+h' : 'Meta+Alt+f';

filesTest('replace writes one match, then all of them as one undo step', async ({ relaunch }) => {
  const { window: page } = await openFile(relaunch, editSnap(base));
  await page.locator(`[data-testid="repo-file-editor"] ${part('editor-lines')}`).click();
  await page.keyboard.press(replaceChord(page));
  await expect(page.locator(part('find-replace-input'))).toHaveCount(0);
  await page.keyboard.press('Escape');

  await startEditing(page);
  await page.keyboard.type('zz zz zz');
  await page.keyboard.press(replaceChord(page));
  await page.locator(part('find-input')).fill('zz');
  await page.locator(part('find-replace-input')).fill('b');
  await page.locator(part('find-replace-one')).click();
  await expect.poll(() => editorText(page)).toBe(`${base.text}b zz zz`);
  await page.locator(part('find-replace-all')).click();
  await expect.poll(() => editorText(page)).toBe(`${base.text}b b b`);

  await page.locator(`[data-testid="repo-file-editor"] ${part('editor-lines')}`).click();
  await page.keyboard.press(`${mod(page)}+z`);
  await expect.poll(() => editorText(page)).toBe(`${base.text}b zz zz`);
});

filesTest('Tab indents by 4 where the text shows no indent of its own', async ({ relaunch }) => {
  const { window: page } = await openFile(relaunch, editSnap(base));
  await startEditing(page);
  await page.keyboard.press('Tab');
  await page.keyboard.type('x');
  await expect.poll(() => editorText(page)).toBe(`${base.text}    x`);
});

filesTest('delete line, cut line, F3 and a bracket over a selection', async ({ relaunch }) => {
  const { window: page } = await openFile(relaunch, editSnap(base));
  await startEditing(page);
  await page.keyboard.type('one\ntwo');
  // The GPUI editor has no Delete Line command, so the second line is typed away there.
  if (otherDriver(page)) {
    for (let i = 0; i < '\ntwo'.length; i++) await page.keyboard.press('Backspace');
  } else await page.keyboard.press(`${mod(page)}+Shift+K`);
  await expect.poll(() => editorText(page)).toBe(`${base.text}one`);

  // Cut with nothing selected takes the caret's line.
  await page.keyboard.press('ControlOrMeta+x');
  await expect.poll(() => editorText(page)).toBe(base.text.trimEnd());
  await page.keyboard.press('ControlOrMeta+v');
  // It goes back as a line, above the caret's, wherever in that line the caret is.
  await expect.poll(() => editorText(page)).toBe(`one\n${base.text.trimEnd()}`);

  await page.keyboard.press('ControlOrMeta+End');
  await page.keyboard.type('\nzz zz');
  await page.keyboard.press('Home');
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('F3');
  await page.keyboard.type('(');
  await expect.poll(() => editorText(page)).toBe(`one\n${base.text.trimEnd()}\nzz (`);
});

filesTest('Cut with nothing selected in a field keeps the clipboard', async ({ relaunch }) => {
  const { window: page } = await openFile(relaunch, editSnap(base));
  await page.locator(`[data-testid="repo-file-editor"] ${part('editor-lines')}`).click();
  await page.keyboard.press(`${mod(page)}+f`);
  const find = page.locator(part('find-input'));
  await find.fill('kept');
  await find.press('ControlOrMeta+a');
  await find.press('ControlOrMeta+c');
  await find.press('End');
  await find.press('ControlOrMeta+x');
  await find.fill('');
  await find.press('ControlOrMeta+v');
  await expect(find).toHaveValue('kept');
});
