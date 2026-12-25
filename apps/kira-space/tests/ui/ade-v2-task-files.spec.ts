import { defaultSettings } from '../support/appConstants';
import {
  classList,
  codicon,
  expect,
  fileIcon,
  part,
  taskFilesWindowTest as test,
  type UiPage,
} from './fixtures';
import {
  FILES_BRANCH,
  FILES_TASK,
  openFilesWindow,
  openTaskFile,
  taskDirSnaps,
  taskFilesControl,
  taskSearchEvent,
} from './support/adeV2';
import { t } from './support/capture';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';
import { emitWailsEvent } from './support/mockRuntime';

const rowPaths = async (page: UiPage) =>
  Promise.all(
    (await page.locator(t('ade-files-row')).all()).map((e) =>
      e.getAttribute('data-path', { timeout: 500 }).catch(() => null),
    ),
  );
async function expectOpenedInEditor(control: Parameters<typeof calls>[0], path: string) {
  await expect.poll(() => calls(control, IPC.adeTaskFileOpenInEditor)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskFileOpenInEditor)[0]?.args).toEqual({
    branchId: FILES_BRANCH,
    path,
  });
}
const editorText = (page: UiPage) =>
  page.locator(`${t('ade-files-viewer')} ${part('editor-lines')}`);

interface DirListing {
  entries: { name: string; dir: boolean }[];
  root: string;
  main: boolean;
}
interface Found {
  paths: { path: string; dir: boolean }[];
}

test('contract: the tree lists the worktree files, every folder collapsed', async ({
  relaunch,
}) => {
  const { window: page, control } = await openFilesWindow(relaunch, taskFilesControl());
  const listing = contract<DirListing>('ade-task-files', 'list');
  await expect(page.locator(t('ade-files-row')).first()).toBeVisible();
  const roots = listing.entries.map((e) => e.name).sort();
  await expect.poll(async () => [...(await rowPaths(page))].sort()).toEqual(roots);
  // The linked worktree's .git is a file entry, listed like any other.
  await expect(page.locator('[data-testid="ade-files-row"][data-path=".git"]')).toBeVisible();
  // Git status badges come from the separate status call.
  await expect(
    page.locator('[data-testid="ade-files-row"][data-path="README.md"]'),
  ).toHaveAttribute('data-status', '?');
  expect(calls(control, IPC.adeTaskFilesStatus)[0]?.args).toEqual({ branchId: FILES_BRANCH });
  const src = page.locator('[data-testid="ade-files-row"][data-path="src"]');
  await expect(src).toHaveAttribute('aria-expanded', 'false');
  await expect(page.locator('[data-testid="ade-files-row"][data-path^="src/"]')).toHaveCount(0);
  expect(calls(control, IPC.adeTaskFiles).map((c) => c.args)).toEqual([
    { branchId: FILES_BRANCH, dir: '' },
  ]);
  await expect(page.locator(t('ade-files-viewer-empty'))).toBeVisible();
  // A folder is listed when it opens, never before.
  await src.click();
  await expect
    .poll(() => calls(control, IPC.adeTaskFiles).map((c) => c.args))
    .toContainEqual({ branchId: FILES_BRANCH, dir: 'src' });
  const a = page.locator('[data-testid="ade-files-row"][data-path="src/a.go"]');
  await expect(a).toBeVisible();
  await page.locator(t('ade-files-refresh')).click();
  await expect.poll(() => calls(control, IPC.adeTaskFiles).length).toBeGreaterThan(1);
  await expect(a).toBeVisible();
});

// Backend half: adeflow TestTaskFilesEnv (find lists every name on disk, .git and node_modules
// included).
test('contract: the name filter finds names anywhere on disk, under their folders', async ({
  relaunch,
}) => {
  const { window: page, control } = await openFilesWindow(relaunch, taskFilesControl());
  await expect(page.locator(t('ade-files-row')).first()).toBeVisible();
  await page.locator(t('ade-files-filter')).fill('ENV');
  const found = contract<Found>('ade-task-files', 'find');
  const withParents = new Set<string>();
  for (const { path } of found.paths) {
    const parts = path.split('/');
    for (let i = 1; i <= parts.length; i++) withParents.add(parts.slice(0, i).join('/'));
  }
  await expect
    .poll(async () => [...(await rowPaths(page))].sort())
    .toEqual([...withParents].sort());
  await expect(
    page.locator('[data-testid="ade-files-row"][data-path="node_modules/pkg/.env"]'),
  ).toBeVisible();
  expect(calls(control, IPC.adeTaskFilesFind)[0]?.args).toEqual({
    branchId: FILES_BRANCH,
    query: 'ENV',
  });
  // A folder that only the filter shows is still a folder: a click opens no file.
  await page.locator('[data-testid="ade-files-row"][data-path="node_modules"]').click();
  await expect(page.locator(t('ade-files-viewer-empty'))).toBeVisible();
  expect(calls(control, IPC.adeTaskFileRead)).toHaveLength(0);
  await page.locator(t('ade-files-filter')).fill('');
  await expect.poll(() => rowPaths(page)).toContain('README.md');
});

test('contract: a file opens in the read-only viewer', async ({ relaunch }) => {
  const { window: page, control } = await openFilesWindow(relaunch, taskFilesControl());
  await openTaskFile(page, 'README.md');
  const read = contract<{ text: string }>('ade-task-files', 'read');
  await expect(editorText(page)).toContainText('the needle is here');
  expect(read.text).toContain('the needle is here');
  expect(calls(control, IPC.adeTaskFileRead)[0]?.args).toEqual({
    branchId: FILES_BRANCH,
    path: 'README.md',
  });
  await expect(page.locator(t('ade-files-view-toggle'))).toBeVisible();
  await page.locator(t('ade-files-view-reading')).click();
  await expect(page.locator(t('ade-files-markdown'))).toContainText('Readme');
});

// Backend half: adeflow TestTaskFileBlame. An uncommitted line answers the all-zero sha.
test('contract: the viewer shows inline blame, Uncommitted for an edited line, and the setting hides it', async ({
  relaunch,
}) => {
  const committed = contract<{ author: string; summary: string }>(
    'ade-task-files',
    'AdeTaskService.TaskFileBlame#committed',
  );
  const uncommitted = contract<object>(
    'ade-task-files',
    'AdeTaskService.TaskFileBlame#uncommitted',
  );
  const { window: page, control } = await openFilesWindow(
    relaunch,
    taskFilesControl([{ channel: IPC.adeTaskFileBlame, response: committed }]),
  );
  await openTaskFile(page, 'README.md');
  await expect(editorText(page)).toContainText('the needle is here');
  const inline = page.locator(part('editor-blame'));

  await editorText(page).click();
  await page.keyboard.press('ArrowUp');
  await page.keyboard.press('ArrowUp');
  await page.keyboard.press('ArrowDown');
  await expect(inline).toContainText(committed.author);
  await expect(inline).toContainText(committed.summary);
  const bar = page.locator('[data-testid="blame-status"]');
  await expect(bar).toContainText(committed.author);
  await expect(bar).not.toContainText(committed.summary);
  await expect
    .poll(() => calls(control, IPC.adeTaskFileBlame).map((c) => c.args))
    .toContainEqual({ branchId: FILES_BRANCH, path: 'README.md', line: 2 });

  control.respond(IPC.adeTaskFileBlame, uncommitted);
  await page.keyboard.press('ArrowDown');
  await expect(inline).toHaveText(/Uncommitted/);

  await emitWailsEvent(page, IPC.settingsChanged, {
    ...defaultSettings,
    appearance: { ...defaultSettings.appearance, inlineBlame: false },
  });
  await expect(inline).toHaveCount(0);
});

test('contract: search lists matches and a match opens its file', async ({ relaunch }) => {
  const { window: page, control } = await openFilesWindow(relaunch, taskFilesControl());
  await page.locator(t('ade-files-mode-search')).click();
  const input = page.locator(t('ade-files-search-input'));
  await input.fill('needle');
  await input.press('Enter');
  await expect.poll(() => calls(control, IPC.adeTaskFilesSearch)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskFilesSearch)[0]?.args).toMatchObject({
    branchId: FILES_BRANCH,
    query: 'needle',
  });
  await emitWailsEvent(page, IPC.codeSearch, taskSearchEvent());
  const hits = contract<Record<string, number[]>>('ade-task-files', 'search');
  const files = page.locator(t('ade-files-search-file-row'));
  await expect(files).toHaveCount(Object.keys(hits).length);
  await expect(page.locator(t('ade-files-search-row'))).toHaveCount(
    Object.values(hits).reduce((n, lines) => n + lines.length, 0),
  );
  await page.locator(`${t('ade-files-search-row')}[data-path="README.md"]`).click();
  await expect(page.locator(`${t('ade-files-viewer')}[data-path="README.md"]`)).toBeVisible();
  await expect(editorText(page)).toContainText('the needle is here');
});

// The kira:code:search subscription and the merge-by-path insert: Go tests cannot reach either.
test('search results stream out of order and merge by path', async ({ relaunch }) => {
  const { window: page, control } = await openFilesWindow(
    relaunch,
    taskFilesControl([
      { channel: IPC.adeTaskFilesSearch, response: { searchId: 'search-1' }, hold: true },
    ]),
  );
  await page.locator(t('ade-files-mode-search')).click();
  const input = page.locator(t('ade-files-search-input'));
  await input.fill('const');
  await input.press('Enter');

  const group = (path: string) => ({
    path,
    truncated: false,
    matches: [
      {
        line: 1,
        column: 8,
        endColumn: 13,
        preview: `export const ${path[0]} = 1;`,
        previewMatchStart: 7,
        previewMatchEnd: 12,
        truncatedStart: false,
        truncatedEnd: false,
      },
    ],
  });
  // b.ts arrives first, before the start's reply; the event overtakes the reply and must not be
  // dropped.
  await emitWailsEvent(page, IPC.codeSearch, {
    searchId: 'search-1',
    seq: 0,
    files: [group('b.ts')],
    done: false,
  });
  control.release(IPC.adeTaskFilesSearch);
  const fileRows = page.locator(t('ade-files-search-file-row'));
  await expect(fileRows).toHaveCount(1);

  await emitWailsEvent(page, IPC.codeSearch, {
    searchId: 'search-1',
    seq: 1,
    files: [group('a.ts')],
    done: true,
    stats: { filesScanned: 2, filesMatched: 2, filesSkipped: 0, matches: 2, truncated: false },
  });
  await expect(fileRows).toHaveCount(2);
  await expect(fileRows.nth(0)).toHaveAttribute('data-path', 'a.ts');
  await expect(fileRows.nth(1)).toHaveAttribute('data-path', 'b.ts');
  await expect(page.locator(t('ade-files-search-status'))).toContainText('2 results in 2 files');
});

test('a file whose matches were cut says so', async ({ relaunch }) => {
  const { window: page } = await openFilesWindow(
    relaunch,
    taskFilesControl([{ channel: IPC.adeTaskFilesSearch, response: { searchId: 'search-1' } }]),
  );
  await page.locator(t('ade-files-mode-search')).click();
  const input = page.locator(t('ade-files-search-input'));
  await input.fill('const');
  await input.press('Enter');
  await emitWailsEvent(page, IPC.codeSearch, {
    searchId: 'search-1',
    seq: 0,
    files: [{ path: 'a.ts', truncated: true, matches: [] }],
    done: true,
    stats: { filesScanned: 1, filesMatched: 1, filesSkipped: 0, matches: 0, truncated: false },
  });
  await page.locator(t('ade-files-search-cut')).hover();
  await expect(page.locator('[data-slot="tooltip-content"]')).toContainText(
    'This file hit the per-file match cap, so not every match is shown',
  );
});

test('file rows carry per-language icons, directories keep their codicon', async ({ relaunch }) => {
  const { window: page } = await openFilesWindow(
    relaunch,
    taskFilesControl(taskDirSnaps(FILES_BRANCH, { '': ['src/', 'app.ts', 'main.go'] })),
  );
  const row = (path: string) => page.locator(`${t('ade-files-row')}[data-path="${path}"]`);
  const icon = (path: string) => fileIcon(page, row(path), part('tree-node-icon')).icon;
  await expect(icon('main.go')).toBeVisible();
  await expect(icon('app.ts')).toBeVisible();
  const drawn = (path: string) =>
    icon(path).getAttribute(fileIcon(page, row(path), part('tree-node-icon')).drawnBy);
  expect(await drawn('main.go')).not.toBe(await drawn('app.ts'));

  // The src folder keeps a codicon glyph, not a file icon.
  const dir = row('src');
  await expect(dir.locator(`${codicon('folder')}, ${codicon('folder-opened')}`)).toHaveCount(1);
  await expect(icon('src')).toHaveCount(0);
});

test('contract: a refused read shows the message in the viewer', async ({ relaunch }) => {
  const refusal = contract<{ code: string; message: string }>('ade-task-files', 'refusal');
  const { window: page } = await openFilesWindow(
    relaunch,
    taskFilesControl([
      {
        channel: IPC.adeTaskFileRead,
        args: { branchId: FILES_BRANCH, path: 'escape' },
        error: refusal,
      },
      {
        channel: IPC.adeTaskFileRead,
        args: { branchId: FILES_BRANCH, path: 'README.md' },
        response: contract('ade-task-files', 'read'),
      },
    ]),
  );
  await page.locator(`${t('ade-files-row')}[data-path="escape"]`).click();
  await expect(page.locator(t('ade-files-viewer-error'))).toContainText(refusal.message);
});

const menuItem = (id: string) => t(`menu-item-${id}`);
async function rowMenu(page: UiPage, path: string, id: string): Promise<void> {
  await page.locator(`${t('ade-files-row')}[data-path="${path}"]`).click({ button: 'right' });
  await page.locator(menuItem(id)).click();
}

test('the header buttons reveal and open the open file, else the root; same look, with labels', async ({
  relaunch,
}) => {
  const { window: page, control } = await openFilesWindow(relaunch, taskFilesControl());
  const reveal = page.locator(t('ade-files-reveal'));
  const editor = page.locator(t('ade-files-open-editor'));
  await expect(reveal).toHaveText('Reveal in file manager');
  await expect(editor).toHaveText('Open in VS Code');
  await expect(reveal.locator(`${codicon('folder-opened')}`)).toBeVisible();
  await expect(editor.locator(`${codicon('code')}`)).toBeVisible();
  const look = async (l: typeof reveal) => [
    await l.getAttribute('data-variant'),
    await l.getAttribute('data-size'),
  ];
  expect(await look(reveal)).toEqual(await look(editor));
  expect(await look(reveal)).toEqual(['toolbar', 'kira']);
  // Neither gets a style of its own.
  expect(await classList(page, reveal)).toBe(await classList(page, editor));
  await expect(reveal).toHaveCSS('height', '22px');
  await reveal.click();
  await expect.poll(() => calls(control, IPC.adeTaskFileReveal)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskFileReveal)[0]?.args).toEqual({
    branchId: FILES_BRANCH,
    path: '',
  });
  await openTaskFile(page, 'README.md');
  await editor.click();
  await expectOpenedInEditor(control, 'README.md');
  await expect(page.locator(t('ade-files-launch-error'))).toHaveCount(0);
});

test('the row menu reveals and opens the row file', async ({ relaunch }) => {
  const { window: page, control } = await openFilesWindow(relaunch, taskFilesControl());
  await page.locator(`${t('ade-files-row')}[data-path="README.md"]`).click({ button: 'right' });
  await expect(page.locator(menuItem('reveal'))).toContainText('Reveal in file manager');
  await page.locator(menuItem('reveal')).click();
  await expect.poll(() => calls(control, IPC.adeTaskFileReveal)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskFileReveal)[0]?.args).toEqual({
    branchId: FILES_BRANCH,
    path: 'README.md',
  });
  await rowMenu(page, 'README.md', 'open-in-editor');
  await expectOpenedInEditor(control, 'README.md');
});

test('contract: a missing editor shows its message', async ({ relaunch }) => {
  const missing = contract<{ code: string; message: string }>('ade-task-files', 'editorMissing');
  const { window: page } = await openFilesWindow(
    relaunch,
    taskFilesControl([{ channel: IPC.adeTaskFileOpenInEditor, error: missing }]),
  );
  await rowMenu(page, 'README.md', 'open-in-editor');
  await expect(page.locator(t('ade-files-launch-error'))).toContainText(missing.message);
});

test('a build with no launchers shows neither header button nor row menu item', async ({
  relaunch,
}) => {
  const { window: page } = await openFilesWindow(
    relaunch,
    taskFilesControl([
      { channel: IPC.adeTaskFilesLaunchers, response: { reveal: 'none', editor: false } },
    ]),
  );
  await expect(page.locator(t('ade-files-refresh'))).toBeVisible();
  await expect(page.locator(t('ade-files-reveal'))).toHaveCount(0);
  await expect(page.locator(t('ade-files-open-editor'))).toHaveCount(0);
  await page.locator(`${t('ade-files-row')}[data-path="README.md"]`).click({ button: 'right' });
  await expect(page.locator(menuItem('reveal'))).toHaveCount(0);
  await expect(page.locator(menuItem('open-in-editor'))).toHaveCount(0);
});

test('contract: ignored and git entries list in the tree', async ({ relaunch }) => {
  const listing = contract<DirListing>('ade-task-files', 'list#env');
  const names = listing.entries.map((e) => e.name);
  expect(names).toEqual(expect.arrayContaining(['.env', '.git', 'node_modules', 'debug.log']));
  const { window: page } = await openFilesWindow(
    relaunch,
    taskFilesControl([{ channel: IPC.adeTaskFiles, response: listing }]),
  );
  for (const name of ['.env', '.git', 'node_modules', 'debug.log', 'svc']) {
    await expect(page.locator(`${t('ade-files-row')}[data-path="${name}"]`)).toBeVisible();
  }
});

// Backend half: adeflow TestTaskFiles ("read#gitFile") and TestTaskFileEdit (the write refusal).
test('contract: a .git pointer file opens read only', async ({ relaunch }) => {
  const { window: page } = await openFilesWindow(
    relaunch,
    taskFilesControl([
      {
        channel: IPC.adeTaskFileRead,
        args: { branchId: FILES_BRANCH, path: '.git' },
        // The recorded stat is masked.
        response: {
          ...contract<object>('ade-task-files', 'read#gitFile'),
          stat: { hash: 'h', size: 0 },
        },
      },
    ]),
  );
  await openTaskFile(page, '.git');
  await expect(page.locator(t('ade-files-read-only'))).toBeVisible();
  await expect(page.locator(t('ade-files-read-only'))).toContainText('Read-only');
});

test('contract: a task without a worktree shows the main worktree, collapsed', async ({
  relaunch,
}) => {
  const { window: page, control } = await openFilesWindow(
    relaunch,
    taskFilesControl([
      { channel: IPC.adeTaskFiles, response: contract('ade-task-files', 'list#main') },
    ]),
    'T_alerts',
  );
  const main = contract<DirListing>('ade-task-files', 'list#main');
  expect(main.main).toBe(true);
  await expect(page.locator(t('ade-files-main'))).toBeVisible();
  await expect(page.locator(t('ade-files-branch'))).toHaveCount(0);
  await expect
    .poll(() => calls(control, IPC.adeTaskFiles)[0]?.args)
    .toEqual({ branchId: 'd_alerts_api', dir: '' });
  const roots = main.entries.map((e) => e.name).sort();
  await expect.poll(async () => [...(await rowPaths(page))].sort()).toEqual(roots);
  await expect(page.locator('[data-testid="ade-files-row"][data-path^="src/"]')).toHaveCount(0);
});

test('contract: a missing main worktree shows the refusal', async ({ relaunch }) => {
  const refusal = contract<{ code: string; message: string }>('ade-task-files', 'noMainWorktree');
  const { window: page } = await openFilesWindow(
    relaunch,
    taskFilesControl([{ channel: IPC.adeTaskFiles, error: refusal }]),
    'T_alerts',
  );
  await expect(page.locator(t('ade-files-error'))).toContainText(refusal.message);
});

test('contract: the window shows the branch row it opened for, with no second selector', async ({
  relaunch,
}) => {
  const target = contract<{ branchId: string }>('ade-task-files', 'window');
  const { window: page, control } = await openFilesWindow(
    relaunch,
    taskFilesControl([{ channel: IPC.adeTaskFiles, response: contract('ade-task-files', 'list') }]),
    'T_bill',
    'b_bill',
  );
  await expect(page.locator(t('ade-files-body'))).toBeVisible();
  await expect(page.locator(t('ade-files-branch'))).toHaveCount(0);
  await expect
    .poll(() => calls(control, IPC.adeTaskFiles)[0]?.args)
    .toEqual({
      branchId: 'b_bill',
      dir: '',
    });
  expect(Object.keys(target)).toContain('branchId');
  expect(
    calls(control, IPC.adeTaskFiles).every(
      (c) => (c.args as { branchId: string }).branchId === 'b_bill',
    ),
  ).toBe(true);
});

test('contract: a push opens the file in the viewer at its line', async ({ relaunch }) => {
  const open = contract<{ path: string; line: number }>('ade-task-files', 'openEvent');
  const { window: page, control } = await openFilesWindow(
    relaunch,
    taskFilesControl([
      {
        channel: IPC.adeTaskFileRead,
        args: { branchId: FILES_BRANCH, path: open.path },
        response: contract('ade-task-files', 'read'),
      },
    ]),
  );
  await expect(page.locator(t('ade-files-viewer-empty'))).toBeVisible();
  // The push is a signal: the window drains the target and opens what Go kept there.
  control.respond(IPC.adeTaskFilesWindowTarget, {
    ...contract<object>('ade-task-files', 'window'),
    branchId: FILES_BRANCH,
    open,
  });
  await emitWailsEvent(page, IPC.adeTaskFilesOpen, open);
  await expect(
    page.locator(`[data-testid="ade-files-viewer"][data-path="${open.path}"]`),
  ).toBeVisible();
});

test('a push with nothing kept on the target opens nothing', async ({ relaunch }) => {
  const open = contract<{ path: string; line: number }>('ade-task-files', 'openEvent');
  const { window: page, control } = await openFilesWindow(relaunch);
  await expect(page.locator(t('ade-files-viewer-empty'))).toBeVisible();
  const before = calls(control, IPC.adeTaskFilesWindowTarget).length;
  await emitWailsEvent(page, IPC.adeTaskFilesOpen, open);
  await expect
    .poll(() => calls(control, IPC.adeTaskFilesWindowTarget).length)
    .toBeGreaterThan(before);
  await expect(page.locator(t('ade-files-viewer-empty'))).toBeVisible();
});

test('a path carried by the boot target opens at once', async ({ relaunch }) => {
  const { window: page, control } = await openFilesWindow(
    relaunch,
    taskFilesControl(),
    FILES_TASK,
    FILES_BRANCH,
    { path: 'README.md', line: 3 },
  );
  await expect(
    page.locator('[data-testid="ade-files-viewer"][data-path="README.md"]'),
  ).toBeVisible();
  // Once listening, the view asks the target again for a push that came before it (boot + drain).
  await expect
    .poll(() => calls(control, IPC.adeTaskFilesWindowTarget).length)
    .toBeGreaterThanOrEqual(2);
});
