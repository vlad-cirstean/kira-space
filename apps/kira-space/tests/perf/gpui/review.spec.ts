import { expect, reviewTest } from '../../ui/fixtures';
import { GIT, reviewControl, t, webAppRepoControl } from '../../ui/support/reviewHunkDiff';
import { holdScroll, stats, timed, wheeled } from './timing';

const LINES = 400;
const fileList = (count: number) =>
  Array.from({ length: count }, (_, i) => ({
    change: {
      kind: 'modified',
      path: `pkg${String(i % 40).padStart(2, '0')}/sub${i % 7}/file${String(i).padStart(4, '0')}.ts`,
      similarity: 0,
    },
    review: { kind: i % 2 ? 'full' : 'none', changedSinceReview: i % 10 === 0 },
  }));
const TEXT = Array.from({ length: LINES }, (_, i) => `export const v${i} = ${i};\n`).join('');

type Relaunch = Parameters<Parameters<typeof reviewTest>[2]>[0]['relaunch'];

async function openReview(relaunch: Relaunch, count: number) {
  const { window: page } = await relaunch({
    control: reviewControl([...webAppRepoControl()]),
    gitStream: {
      ...GIT,
      extraResults: {
        ...GIT.extraResults,
        'review.files': { ...GIT.extraResults['review.files'], files: fileList(count) },
        'file.read': { kind: 'found', content: TEXT },
        'review.snapshot': { kind: 'none', text: null, reviewedAtSha: null },
        'review.fileDiff': {
          path: 'x',
          deltaSource: 'noSnapshot',
          body: { kind: 'text', hunks: [] },
          reviewedRanges: [],
          lineCount: LINES,
          reviewedAtSha: null,
        },
        'review.mark': { review: { kind: 'full', changedSinceReview: false } },
        'review.markMany': { results: [] },
      },
    },
  });
  const rows = page.locator(`${t('review-files-tree')} ${t('file-tree-row')}`);
  await expect(rows.first()).toBeVisible();
  return { page, rows };
}

// Ceilings are the web probe's recorded times: boot, the slowest file open and the slowest mark.
reviewTest('review window file list, 3000 files', async ({ relaunch }) => {
  const started = performance.now();
  const { page, rows } = await openReview(relaunch, 3000);
  expect.soft(stats('review-boot', [performance.now() - started]).max).toBeLessThanOrEqual(1124);

  const fileRows = rows.filter({ hasText: '.ts' });
  const opens: number[] = [];
  for (let k = 1; k <= 5; k++) {
    opens.push(
      await timed(async () => {
        await fileRows.nth(k).click();
        await expect(page.locator(t('repo-diff-editor'))).toBeVisible();
      }),
    );
  }
  expect.soft(stats('review-file-open', opens).max).toBeLessThanOrEqual(955);

  const marks: number[] = [];
  for (let k = 0; k < 3; k++) {
    const box = rows.nth(10 + k * 3).getByRole('checkbox');
    marks.push(await timed(() => box.click()));
  }
  expect.soft(stats('review-mark', marks).max).toBeLessThanOrEqual(287);

  holdScroll(
    'review-files-scroll',
    await wheeled(page.locator(`${t('review-files-tree')} [role="tree"]`)),
  );
});

// The web recorded 316 ms at 50,000 files, 150 ms of it the input pause, which costs the app nothing.
reviewTest('review window filter, 50000 files', async ({ relaunch }) => {
  const { page, rows } = await openReview(relaunch, 50_000);
  const fileRows = rows.filter({ hasText: '.ts' });
  await page.click(t('review-filter-toggle'));
  const filter = await timed(async () => {
    await page.keyboard.type('file12');
    await expect.poll(() => fileRows.first().innerText()).toContain('file12');
  });
  expect(stats('review-filter-50000', [filter]).max).toBeLessThanOrEqual(166);
});
