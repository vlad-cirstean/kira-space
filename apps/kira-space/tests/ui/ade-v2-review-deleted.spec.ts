import { expect, part, reviewTest, type UiLocator, type UiPage, windowEvent } from './fixtures';
import { contract } from './support/contract';
import { IPC } from './support/ipcChannels';
import {
  GIT,
  type Relaunch,
  renderedLine,
  reviewControl,
  t,
  target,
  webAppRepoControl,
} from './support/reviewHunkDiff';

const WORKING = 'ade-review-working';
const workingFiles = contract<{ files: { path: string }[] }>(
  WORKING,
  'AdeTaskService.ReviewWorking',
);
const goneDiff = contract<{ path: string; head: { text: string } }>(
  WORKING,
  'AdeTaskService.ReviewWorkingDiff#deleted',
);
const COMMITTED = 'git-review-deleted';
const committedFiles = contract<{ files: { change: { path: string } }[] }>(
  COMMITTED,
  'git:review.files',
);
const committedLeft = contract<{ content: string }>(COMMITTED, 'git:file.read#left');

const REPOS = [...webAppRepoControl()];

const openWorking = (relaunch: Relaunch, diff: object = goneDiff) =>
  relaunch({
    control: reviewControl([
      ...REPOS,
      {
        channel: IPC.adeTaskReviewWorking,
        response: { ...workingFiles, worktree: target.worktree },
      },
      { channel: IPC.adeTaskReviewWorkingDiff, response: diff },
      {
        channel: IPC.adeTaskReviewWorkingFile,
        response: {
          ...contract<object>(
            'ade-review-working-review',
            'AdeTaskService.ReviewWorkingFile#unreviewed',
          ),
          path: goneDiff.path,
        },
      },
    ]),
    gitStream: GIT,
  });

const openCommitted = (relaunch: Relaunch) =>
  relaunch({
    control: reviewControl(REPOS),
    gitStream: {
      ...GIT,
      extraResults: {
        ...GIT.extraResults,
        // The contract masks the commits; a diff opens only between two named ones.
        'review.files': {
          ...committedFiles,
          branchTip: 'a'.repeat(40),
          mergeBase: 'b'.repeat(40),
        },
        'file.read': {
          __sequence: [committedLeft, contract(COMMITTED, 'git:file.read#right')],
        },
        'review.snapshot': { kind: 'none', text: null, reviewedAtSha: null },
        'review.fileDiff': {
          path: 'a.txt',
          deltaSource: 'noSnapshot',
          body: { kind: 'text', hunks: [] },
          reviewedRanges: [],
          lineCount: 0,
          reviewedAtSha: null,
        },
      },
    },
  });

async function expectOldTextAlone(page: UiPage, oldText: string): Promise<UiLocator> {
  const host = page.locator(t('repo-diff-editor'));
  await expect(page.locator(t('repo-diff-deleted'))).toHaveText('Deleted', { timeout: 15_000 });
  const firstLine = oldText.split('\n')[0] ?? '';
  await expect(renderedLine(host, firstLine)).toHaveCount(1);
  await expect(host.locator(part('diff-editor'))).toHaveCount(0);
  await expect(host.locator(part('diff-modified'))).toHaveCount(0);
  await expect(
    host.locator(
      `${part('diff-char-delete')}, ${part('diff-line-insert')}, ${part('diff-line-delete')}`,
    ),
  ).toHaveCount(0);
  const contentLines = oldText.replace(/\n$/, '').split('\n').length;
  await expect(host.locator(part('diff-line-removed'))).toHaveCount(contentLines);
  await expect(page.locator(t('repo-diff-layout-side-by-side'))).toHaveCount(0);
  await expect(page.locator(t('repo-diff-go-to-file'))).toHaveCount(0);
  await renderedLine(host, firstLine).hover();
  await expect(host.locator(part('review-line-number-added'))).toHaveCount(0);
  return host;
}

reviewTest('an uncommitted deleted file reads as its old text', async ({ relaunch }) => {
  const { window: page } = await openWorking(relaunch);
  await page.locator(t('ade-review-window')).waitFor();
  await page
    .locator(`${t('review-working-tree')} ${t('file-tree-row')}`, { hasText: goneDiff.path })
    .click();
  await expectOldTextAlone(page, goneDiff.head.text);
  await expect(page.locator(t('repo-diff-uncommitted'))).toHaveText('Uncommitted');
});

reviewTest('a committed deleted file reads as its old text', async ({ relaunch }) => {
  const { window: page } = await openCommitted(relaunch);
  await page.locator(t('ade-review-window')).waitFor();
  const path = committedFiles.files[0]?.change.path ?? '';
  await page.locator(`${t('review-files-tree')} ${t('file-tree-row')}`, { hasText: path }).click();
  await expectOldTextAlone(page, committedLeft.content);
  await expect(page.locator(t('repo-diff-uncommitted'))).toHaveCount(0);
});

reviewTest('a deleted file restored on disk switches to a diff', async ({ relaunch }) => {
  const { window: page, control: mock } = await openWorking(relaunch);
  await page.locator(t('ade-review-window')).waitFor();
  await page
    .locator(`${t('review-working-tree')} ${t('file-tree-row')}`, { hasText: goneDiff.path })
    .click();
  await expectOldTextAlone(page, goneDiff.head.text);

  mock.respond(IPC.adeTaskReviewWorkingDiff, {
    ...goneDiff,
    head: { ...goneDiff.head, text: 'gone.txt\n' },
    worktree: { kind: 'found', text: 'gone.txt\nrestored\n', bytes: 17, limitBytes: 8_388_608 },
    contentHash: 'restored',
  });
  await windowEvent(page, 'blur');
  await windowEvent(page, 'focus');
  const host = page.locator(t('repo-diff-editor'));
  await expect(host.locator(part('diff-modified'))).toHaveCount(1, { timeout: 15_000 });
  await expect(page.locator(t('repo-diff-deleted'))).toHaveCount(0);
});
