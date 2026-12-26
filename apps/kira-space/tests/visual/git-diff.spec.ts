import { expect, look, part, test } from '../ui/fixtures';
import { repoOpenOk } from '../ui/support/gitStreamMock';
import { IPC } from '../ui/support/ipcChannels';
import { restoredRepoTabs } from '../ui/support/repoFiles';

// The diff, file and compare views of the Git module, dumped for the look compare only: the editor
// draws them, so they carry no screenshot baseline of their own.

const REPO = {
  id: 'repo-visual-1',
  name: 'visual-repo',
  root: '/tmp/visual-repo',
  repoId: '/tmp/visual-repo',
  sortOrder: 1,
  color: 'none',
  createdAt: '2026-01-01T00:00:00.000Z',
  hidden: false,
};

const HEAD = 'export const c = 1;\nexport const d = 2;\n';
const WORKTREE = 'export const c = 2;\nexport const d = 2;\nexport const e = 3;\n';
const found = (text: string) => ({
  kind: 'found',
  text,
  bytes: text.length,
  limitBytes: 8 * 1024 * 1024,
});

const LIST = { channel: IPC.codeWorkspaceListRepos, response: [REPO] };

const DIFF_CONTROL = [
  LIST,
  {
    channel: IPC.codeWorkspaceReadDiff,
    args: { id: REPO.id, path: 'c.ts' },
    response: {
      path: 'c.ts',
      language: 'typescript',
      head: found(HEAD),
      worktree: found(WORKTREE),
    },
  },
  restoredRepoTabs(REPO.id, [{ kind: 'repo-diff', path: 'c.ts', active: true }]),
];

test('git module: split diff', async ({ relaunch }) => {
  const { window: page } = await relaunch({
    gitStream: { repoId: REPO.repoId },
    control: DIFF_CONTROL,
  });
  const host = page.locator('[data-testid="repo-diff-editor"]');
  await expect(host.locator(part('diff-modified'))).toContainText('export const e = 3;');
  await look(host, 'git-diff-split.png', { picture: false });
});

test('git module: inline diff', async ({ relaunch }) => {
  const { window: page } = await relaunch({
    gitStream: { repoId: REPO.repoId },
    control: DIFF_CONTROL,
  });
  const host = page.locator('[data-testid="repo-diff-editor"]');
  await expect(host.locator(part('diff-modified'))).toContainText('export const e = 3;');
  await page.locator('[data-testid="repo-diff-layout-inline"]').click();
  await look(host, 'git-diff-inline.png', { picture: false });
});

test('git module: repository file with blame', async ({ relaunch }) => {
  const { window: page } = await relaunch({
    control: [
      LIST,
      {
        channel: IPC.codeWorkspaceReadFile,
        args: { id: REPO.id, path: 'a.ts' },
        response: { ...found(WORKTREE), language: 'typescript' },
      },
      restoredRepoTabs(REPO.id, [{ kind: 'repo-file', path: 'a.ts', active: true }]),
    ],
    gitStream: {
      repoId: REPO.repoId,
      extraResults: {
        'repo.open': repoOpenOk(REPO),
        'blame.line': {
          kind: 'ok',
          sha: 'a'.repeat(40),
          author: 'Fake Author',
          authorTimeSeconds: 1_700_000_000,
          summary: 'Add the constants',
        },
      },
    },
  });
  const editor = page.locator('[data-testid="repo-file-editor"]');
  await editor.locator(part('editor-lines')).click();
  await page.keyboard.press('ArrowDown');
  await expect(page.locator(part('editor-blame'))).toContainText('Fake Author');
  await look(editor, 'git-file-blame.png', { picture: false });
});

test('git module: compare', async ({ relaunch }) => {
  const { window: page } = await relaunch({
    control: [
      LIST,
      restoredRepoTabs(REPO.id, [
        {
          kind: 'repo-multi-diff',
          path: '',
          active: true,
          state: {
            left: 'a'.repeat(40),
            right: 'b'.repeat(40),
            leftLabel: 'old',
            rightLabel: 'new',
            files: ['a.ts', 'b.ts'],
          },
        },
      ]),
    ],
    gitStream: {
      repoId: REPO.repoId,
      extraResults: {
        'repo.open': repoOpenOk(REPO),
        // The open section reads its left side, then its right.
        'file.read': {
          __sequence: [
            { kind: 'found', content: HEAD, bytes: HEAD.length },
            { kind: 'found', content: WORKTREE, bytes: WORKTREE.length },
          ],
        },
      },
    },
  });
  const view = page.locator('[data-testid="repo-multi-diff-view"]');
  await expect(view.locator('[data-testid="repo-multi-diff-toggle"]')).toHaveCount(2);
  await expect(view.locator(part('diff-modified'))).toContainText('export const e = 3;');
  // The web marks the changes after its first paint.
  await expect(view.locator(part('diff-line-insert')).first()).toBeAttached();
  await look(view, 'git-compare.png', { picture: false });
});
