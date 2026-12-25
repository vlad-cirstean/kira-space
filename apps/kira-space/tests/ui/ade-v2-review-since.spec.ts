import { expect, part, reviewTest, type UiLocator } from './fixtures';
import { contract } from './support/contract';
import { IPC } from './support/ipcChannels';
import {
  boxOf,
  change,
  diffLayout,
  GIT,
  type Relaunch,
  renderedLine,
  reviewControl,
  t,
  target,
  webAppRepoControl,
} from './support/reviewHunkDiff';
import {
  expectAddedBackground,
  expectAddedFileStyles,
  expectNoReviewClass,
  expectSinceReviewStyles,
} from './support/reviewOverlays';

// A diff colours the same reviewed or not: partial review shows as a gutter rail, never a content
// background.

const SINCE = 'git-review-since';
const WORKING = 'ade-review-working-review';
const REVIEWED_AT = 'c'.repeat(40);
const TIP = 'a'.repeat(40);
const sinceDiff = contract<{ reviewedRanges: { start: number; end: number }[] }>(
  SINCE,
  'git:review.fileDiff#sinceReview',
);
const working = contract<{ files: { path: string }[] }>(WORKING, 'AdeTaskService.ReviewWorking');
const shown = contract<{ path: string; contentHash: string }>(
  WORKING,
  'AdeTaskService.ReviewWorkingDiff',
);
const workingFile = (variant: 'reviewed' | 'unreviewed') =>
  contract<{
    path: string;
    body: { hunks: { lines: { kind: string; text: string }[] }[] };
    reviewedRanges: { start: number; end: number }[];
  }>(WORKING, `AdeTaskService.ReviewWorkingFile#${variant}`);

const REPOS = [...webAppRepoControl()];

const rails = (pane: UiLocator) =>
  pane.locator(`${part('editor-margin')} ${part('review-line-reviewed')}`);

// Which of the named lines have a box of `marks` level with them.
async function level(pane: UiLocator, marks: UiLocator, names: string[]): Promise<string[]> {
  const tops: number[] = [];
  for (let i = 0; i < (await marks.count()); i++) tops.push((await boxOf(marks.nth(i))).y);
  const out: string[] = [];
  for (const name of names) {
    const line = await boxOf(renderedLine(pane, name));
    if (tops.some((y) => Math.abs(y - line.y) < 2)) out.push(name);
  }
  return out;
}

// The review state shows in the margin alone: nothing else in the pane carries it.
async function onlyInMargin(pane: UiLocator): Promise<void> {
  await expect(pane.locator(part('review-line-reviewed'))).toHaveCount(await rails(pane).count());
}

function openSince(relaunch: Relaunch, ranges = sinceDiff.reviewedRanges, lineCount = 5) {
  const left = contract<{ content: string }>(SINCE, 'git:file.read#left');
  const right = contract<{ content: string }>(SINCE, 'git:file.read#right');
  const diff = contract<{ body: object; path: string }>(SINCE, 'git:review.fileDiff#sinceReview');
  return relaunch({
    control: reviewControl(REPOS),
    gitStream: {
      ...GIT,
      extraResults: {
        ...GIT.extraResults,
        'review.files': {
          branchTip: TIP,
          mergeBase: 'b'.repeat(40),
          files: [
            {
              change: change(diff.path),
              review: {
                kind: 'full',
                changedSinceReview: true,
                reviewedAt: 1,
                reviewedAtSha: REVIEWED_AT,
              },
            },
          ],
        },
        'file.read': { __sequence: [left, right] },
        'review.snapshot': { kind: 'text', text: left.content, reviewedAtSha: REVIEWED_AT },
        'review.fileDiff': {
          ...diff,
          reviewedRanges: ranges,
          lineCount,
          reviewedAtSha: REVIEWED_AT,
        },
        'review.comment.list': { at: TIP, comments: [] },
      },
    },
  });
}

reviewTest('a file changed since its review colours like a normal diff', async ({ relaunch }) => {
  const { window: page } = await openSince(relaunch);
  await page.locator(t('ade-review-window')).waitFor();
  await page
    .locator(`${t('review-files-tree')} ${t('file-tree-row')}`)
    .first()
    .click();
  const host = page.locator(t('repo-diff-editor'));
  const modified = host.locator(part('diff-modified'));
  await expect(renderedLine(modified, 'LINE2')).toHaveCount(1, { timeout: 15_000 });
  await expect(modified.locator(part('diff-line-insert'))).toHaveCount(2);

  const names = ['line1', 'LINE2', 'line3', 'line4', 'line5'];
  const check = async (pane: UiLocator) => {
    // Reviewed unchanged lines have the rail; the two added lines do not.
    await expect.poll(() => level(pane, rails(pane), names)).toEqual(['line1', 'line3', 'line4']);
    await onlyInMargin(pane);
    // Only LINE2 and line5 are coloured as added.
    expect(await level(pane, pane.locator(part('diff-line-insert')), names)).toEqual([
      'LINE2',
      'line5',
    ]);
    await expectSinceReviewStyles(pane);
  };
  await check(modified);
  await expect(host.locator(`${part('diff-original')} ${part('diff-line-delete')}`)).toHaveCount(1);
  await expect(host.locator(part('diff-char-delete')).first()).toBeAttached();

  await page.locator(t('repo-diff-layout-inline')).click();
  await expect.poll(() => diffLayout(host.locator(part('diff-editor')))).toBe('inline');
  await expect(renderedLine(host.locator(part('diff-modified')), 'LINE2')).toHaveCount(1);
  await check(host.locator(part('diff-modified')));
});

reviewTest('a fully reviewed file shows no rail and no tint', async ({ relaunch }) => {
  const { window: page } = await openSince(relaunch, [{ start: 1, end: 5 }]);
  await page.locator(t('ade-review-window')).waitFor();
  await page
    .locator(`${t('review-files-tree')} ${t('file-tree-row')}`)
    .first()
    .click();
  const modified = page.locator(t('repo-diff-editor')).locator(part('diff-modified'));
  await expect(renderedLine(modified, 'LINE2')).toHaveCount(1, { timeout: 15_000 });
  await expect(modified.locator(part('diff-line-insert'))).toHaveCount(2);
  await expect(page.getByTestId('review-hunk-mark').first()).toHaveAttribute(
    'data-review',
    'reviewed',
  );
  await expect(modified.locator(part('review-line-reviewed'))).toHaveCount(0);
  await expectNoReviewClass(modified);
});

const workingControl = (file: object, diff: object) =>
  reviewControl([
    ...REPOS,
    { channel: IPC.adeTaskReviewWorking, response: { ...working, worktree: target.worktree } },
    { channel: IPC.adeTaskReviewWorkingDiff, response: diff },
    { channel: IPC.adeTaskReviewWorkingFile, response: file },
    { channel: IPC.adeTaskReviewWorkingComments, response: { comments: [] } },
  ]);

const textOf = (variant: 'reviewed' | 'unreviewed', kinds: string[]) =>
  workingFile(variant)
    .body.hunks.flatMap((h) => h.lines)
    .filter((l) => kinds.includes(l.kind))
    .map((l) => `${l.text}\n`)
    .join('');
const workingDiff = (head: string, worktree: string) => ({
  ...shown,
  language: 'plaintext',
  head: { kind: 'found', text: head, bytes: 1, limitBytes: 8_388_608 },
  worktree: { kind: 'found', text: worktree, bytes: 1, limitBytes: 8_388_608 },
});

// The same added line, with the diff's own colouring, in an unreviewed and in a reviewed file.
const openAdded = async (relaunch: Relaunch, variant: 'reviewed' | 'unreviewed') => {
  const diff = workingDiff(
    textOf(variant, ['context', 'del']),
    textOf(variant, ['context', 'add']),
  );
  const { window: page } = await relaunch({
    control: workingControl(workingFile(variant), diff),
    gitStream: GIT,
  });
  await page.locator(t('ade-review-window')).waitFor();
  await page
    .locator(`${t('review-working-tree')} ${t('file-tree-row')}`)
    .first()
    .click();
  const modified = page.locator(t('repo-diff-editor')).locator(part('diff-modified'));
  await expect(renderedLine(modified, 'C!')).toHaveCount(1, { timeout: 15_000 });
  await expect(modified.locator(part('diff-line-insert'))).toHaveCount(1);
  // The review paints once the working file loads, after the diff renders.
  await expect(page.getByTestId('review-hunk-mark').first()).toBeAttached();
  expect(await level(modified, modified.locator(part('diff-line-insert')), ['C!'])).toEqual(['C!']);
  return modified;
};

reviewTest(
  'an uncommitted unreviewed added line has only the diff colours',
  async ({ relaunch }) => {
    const modified = await openAdded(relaunch, 'unreviewed');
    await expect(modified.locator(part('review-line-reviewed'))).toHaveCount(0);
    await expectAddedBackground(modified, false);
  },
);

reviewTest(
  'an uncommitted reviewed added line keeps the same diff colours',
  async ({ relaunch }) => {
    const modified = await openAdded(relaunch, 'reviewed');
    await expect.poll(() => level(modified, rails(modified), ['C!'])).toEqual(['C!']);
    await onlyInMargin(modified);
    await expectAddedBackground(modified, true);
  },
);

reviewTest('an added file colours every line the same, reviewed or not', async ({ relaunch }) => {
  const text = 'one\ntwo\nthree\n';
  const file = {
    path: 'new.txt',
    body: {
      kind: 'text',
      hunks: [
        {
          oldStart: 0,
          oldLines: 0,
          newStart: 1,
          newLines: 3,
          heading: '',
          lines: ['one', 'two', 'three'].map((s, i) => ({
            kind: 'add',
            text: s,
            newLine: i + 1,
            noNewlineAtEof: false,
          })),
        },
      ],
    },
    reviewedRanges: [{ start: 1, end: 2 }],
    lineCount: 3,
    contentKind: 'text',
  };
  const diff = {
    ...workingDiff('', text),
    path: 'new.txt',
    head: { kind: 'missing', text: '', bytes: 0, limitBytes: 8_388_608 },
  };
  const { window: page } = await relaunch({
    control: workingControl(file, diff),
    gitStream: GIT,
  });
  await page.locator(t('ade-review-window')).waitFor();
  await page
    .locator(`${t('review-working-tree')} ${t('file-tree-row')}`)
    .first()
    .click();
  const modified = page.locator(t('repo-diff-editor')).locator(part('diff-modified'));
  await expect(renderedLine(modified, 'three')).toHaveCount(1, { timeout: 15_000 });
  const names = ['one', 'two', 'three'];
  // The rail paints once the working file loads, after the diff renders.
  await expect(rails(modified)).toHaveCount(2);
  await expect.poll(() => level(modified, rails(modified), names)).toEqual(['one', 'two']);
  await onlyInMargin(modified);
  const inserts = modified.locator(part('diff-line-insert'));
  expect(await level(modified, inserts, names)).toEqual(names);
  await expectAddedFileStyles(modified);
});
