import { AGENT_PANEL_ON, expect, reviewTest } from './fixtures';
import { contract } from './support/contract';
import { gitStreamParams } from './support/gitStreamMock';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';
import { GIT, renderedLine, reviewControl, t, target } from './support/reviewHunkDiff';

// Uncommitted review: marks and comments on the worktree, apart from the committed review.
// Backend half: adeflow TestReviewWorkingReview, same contract.

const SCENARIO = 'ade-review-working-review';
const working = contract<{
  files: { path: string }[];
  reviews: Record<string, object>;
  contentHashes: Record<string, string>;
}>(SCENARIO, 'AdeTaskService.ReviewWorking');
const file = (variant: 'reviewed' | 'unreviewed') =>
  contract<{
    path: string;
    body: { hunks: { lines: { kind: string; text: string }[] }[] };
    reviewedRanges: { start: number; end: number }[];
  }>(SCENARIO, `AdeTaskService.ReviewWorkingFile#${variant}`);
const shown = contract<{ contentHash: string }>(SCENARIO, 'AdeTaskService.ReviewWorkingDiff');
const markResult = contract<{ files: { path: string; review: object }[] }>(
  SCENARIO,
  'AdeTaskService.ReviewWorkingMark',
);
const markArgs = contract<object>(SCENARIO, 'args:AdeTaskService.ReviewWorkingMark');
const addArgs = contract<object>(SCENARIO, 'args:AdeTaskService.ReviewWorkingCommentAdd');
const added = contract<object>(SCENARIO, 'AdeTaskService.ReviewWorkingCommentAdd');
const listed = contract<{ comments: { path: string; range: { start: number } }[] }>(
  SCENARIO,
  'AdeTaskService.ReviewWorkingComments',
);

const PATH = file('unreviewed').path;
const texts = (kinds: string[]) =>
  file('unreviewed')
    .body.hunks.flatMap((h) => h.lines)
    .filter((l) => kinds.includes(l.kind))
    .map((l) => `${l.text}\n`)
    .join('');
const diff = {
  path: PATH,
  language: 'plaintext',
  head: { kind: 'found', text: texts(['context', 'del']), bytes: 1, limitBytes: 8_388_608 },
  worktree: { kind: 'found', text: texts(['context', 'add']), bytes: 1, limitBytes: 8_388_608 },
  contentHash: shown.contentHash,
};

const REPOS = [
  { channel: IPC.windowsEnsure, response: { mode: 'git' } },
  {
    channel: IPC.codeWorkspaceListRepos,
    response: [
      {
        id: target.codeRepoId,
        name: 'web-app',
        root: '/tmp/web-app',
        repoId: target.gitRepoId,
        sortOrder: 1,
        color: 'none',
        createdAt: '2026-01-01T00:00:00.000Z',
      },
    ],
  },
];

const control = (comments: object[] = []) =>
  reviewControl([
    ...REPOS,
    { channel: IPC.adeTaskReviewWorking, response: { ...working, worktree: target.worktree } },
    { channel: IPC.adeTaskReviewWorkingDiff, response: diff },
    { channel: IPC.adeTaskReviewWorkingFile, response: file('unreviewed') },
    { channel: IPC.adeTaskReviewWorkingMark, response: markResult },
    { channel: IPC.adeTaskReviewWorkingComments, response: { comments } },
    { channel: IPC.adeTaskReviewWorkingCommentAdd, response: added },
  ]);

reviewTest('the agent panel is off by default and the header toggles it', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: reviewControl(), gitStream: GIT });
  await page.locator(t('ade-review-window')).waitFor();
  await expect(page.locator(t('ade-review-right'))).toHaveCount(0);
  await page.locator(t('ade-review-toggle-agent')).click();
  await expect(page.locator(t('ade-review-right'))).toBeVisible();
  await page.locator(t('ade-review-toggle-agent')).click();
  await expect(page.locator(t('ade-review-right'))).toHaveCount(0);
});

reviewTest('a seeded panel preference shows the agent panel', async ({ relaunch }) => {
  const { window: page } = await relaunch({
    control: reviewControl(),
    gitStream: GIT,
    storage: AGENT_PANEL_ON,
  });
  await page.locator(t('ade-review-window')).waitFor();
  await expect(page.locator(t('ade-review-right'))).toBeVisible();
});

reviewTest('committed and uncommitted files sit in separate sections', async ({ relaunch }) => {
  const { window: page, control: mock } = await relaunch({ control: control(), gitStream: GIT });
  await page.locator(t('ade-review-window')).waitFor();
  const committed = page.locator(t('review-committed-header'));
  await expect(committed).toContainText('Committed');
  await expect(committed).toContainText('1 of 3 reviewed');
  const header = page.locator(t('review-working-header'));
  await expect(header).toContainText('Uncommitted');
  await expect(header).toContainText(`0 of ${working.files.length} reviewed`);

  const rows = page.locator(`${t('review-working-tree')} ${t('file-tree-row')}`);
  await expect(rows).toHaveCount(working.files.length);
  const box = rows.first().getByRole('checkbox');
  await expect(box).toHaveCount(1);
  // The contract's file is partly reviewed: a click on its box clears it.
  await expect(box).toHaveAttribute('data-state', 'indeterminate');
  await box.click();
  await expect
    .poll(() => calls(mock, IPC.adeTaskReviewWorkingMark).map((c) => c.args))
    .toContainEqual({
      branchId: target.branchId,
      paths: [working.files[0]?.path],
      reviewed: false,
      ranges: null,
      contentHashes: {
        [working.files[0]?.path ?? '']: working.contentHashes[working.files[0]?.path ?? ''],
      },
    });
});

reviewTest('a working tab is badged and its hunk mark reviews the lines', async ({ relaunch }) => {
  const { window: page, control: mock } = await relaunch({ control: control(), gitStream: GIT });
  await page.locator(t('ade-review-window')).waitFor();
  await page
    .locator(`${t('review-working-tree')} ${t('file-tree-row')}`)
    .first()
    .click();
  await expect(page.locator(t('repo-diff-uncommitted'))).toHaveText('Uncommitted');
  const modified = page.locator(t('repo-diff-editor')).locator('.editor.modified');
  await expect(renderedLine(modified, 'C!')).toHaveCount(1, { timeout: 15_000 });
  const mark = modified.getByTestId('review-hunk-mark');
  await expect(mark).toHaveAttribute('data-state', 'actionable');
  await mark.click();
  await expect.poll(() => calls(mock, IPC.adeTaskReviewWorkingMark).length).toBeGreaterThan(0);
  expect(calls(mock, IPC.adeTaskReviewWorkingMark)[0]?.args).toMatchObject({
    branchId: target.branchId,
    paths: [PATH],
    reviewed: true,
    ranges: (markArgs as { ranges: object[] }).ranges,
    contentHashes: { [PATH]: shown.contentHash },
  });
  // The committed review never hears about it.
  expect(await gitStreamParams(page, 'review.mark')).toHaveLength(0);
});

// Backend half: adeflow TestTaskFileBlame (contract ade-task-files). An uncommitted file's modified
// side is the task worktree, so blame goes through AdeTaskService.TaskFileBlame, not blame.line.
reviewTest(
  'a working tab blames its modified side through the task worktree',
  async ({ relaunch }) => {
    const blame = contract<{ author: string; summary: string }>(
      'ade-task-files',
      'AdeTaskService.TaskFileBlame#committed',
    );
    const { window: page, control: mock } = await relaunch({
      control: [...control(), { channel: IPC.adeTaskFileBlame, response: blame }],
      gitStream: GIT,
    });
    await page.locator(t('ade-review-window')).waitFor();
    await page
      .locator(`${t('review-working-tree')} ${t('file-tree-row')}`)
      .first()
      .click();
    const modified = page.locator(t('repo-diff-editor')).locator('.editor.modified');
    await expect(renderedLine(modified, 'C!')).toHaveCount(1, { timeout: 15_000 });
    await modified.locator('.view-lines').click();
    await page.keyboard.press('ArrowUp');
    await page.keyboard.press('ArrowDown');

    await expect(page.locator('.kira-blame-inline')).toContainText(blame.author);
    const sent = calls(mock, IPC.adeTaskFileBlame).map((c) => c.args);
    expect(sent.length).toBeGreaterThan(0);
    for (const args of sent) {
      expect(args).toMatchObject({ branchId: target.branchId, path: PATH });
      expect((args as { line: number }).line).toBeGreaterThanOrEqual(1);
    }
    expect(await gitStreamParams(page, 'blame.line')).toHaveLength(0);
  },
);

reviewTest(
  'a working comment is composed on the worktree and listed as uncommitted',
  async ({ relaunch }) => {
    const { window: page, control: mock } = await relaunch({ control: control(), gitStream: GIT });
    await page.locator(t('ade-review-window')).waitFor();
    await page
      .locator(`${t('review-working-tree')} ${t('file-tree-row')}`)
      .first()
      .click();
    const modified = page.locator(t('repo-diff-editor')).locator('.editor.modified');
    const line = renderedLine(modified, 'C!');
    await expect(line).toHaveCount(1, { timeout: 15_000 });
    await line.hover();
    await modified.locator('.kira-review-ln-add').click();
    const thread = page.locator(t('review-thread'));
    await expect(thread.getByTestId('review-thread-kind-question')).toBeVisible();
    await expect(thread.getByTestId('review-thread-kind-host')).toHaveCount(0);
    await thread.getByTestId('review-thread-input').fill((addArgs as { body: string }).body);
    await thread.getByTestId('review-thread-send').click();
    await expect
      .poll(() => calls(mock, IPC.adeTaskReviewWorkingCommentAdd).length)
      .toBeGreaterThan(0);
    expect(calls(mock, IPC.adeTaskReviewWorkingCommentAdd)[0]?.args).toMatchObject({
      branchId: target.branchId,
      path: PATH,
      body: (addArgs as { body: string }).body,
      contentHash: shown.contentHash,
    });
    expect(await gitStreamParams(page, 'review.comment.add')).toHaveLength(0);
  },
);

reviewTest('a working comment paints on its line and carries the badge', async ({ relaunch }) => {
  const comment = listed.comments[0];
  if (!comment) throw new Error('contract has no comment');
  const { window: page } = await relaunch({
    control: control(listed.comments),
    gitStream: {
      ...GIT,
      extraResults: {
        ...GIT.extraResults,
        'review.comment.list': {
          at: 'a'.repeat(40),
          comments: listed.comments.map((c, i) => ({ ...c, id: i + 1 })),
        },
      },
    },
  });
  await page.locator(t('ade-review-window')).waitFor();
  await page
    .locator(`${t('review-working-tree')} ${t('file-tree-row')}`)
    .first()
    .click();
  const modified = page.locator(t('repo-diff-editor')).locator('.editor.modified');
  await expect(modified.locator('.kira-review-ln-comment')).toHaveText(
    String(comment.range.start),
    { timeout: 15_000 },
  );
  await page.locator(t('review-pane-comments')).click();
  await expect(page.locator(t('review-comment-uncommitted'))).toHaveText('Uncommitted');
});

reviewTest('a refused hunk mark reloads the file and tells the user', async ({ relaunch }) => {
  const refusal = JSON.parse(
    contract<string>(SCENARIO, 'error:AdeTaskService.ReviewWorkingMark#changed'),
  ) as { code: string; message: string };
  const base = control();
  const { window: page, control: mock } = await relaunch({
    control: [
      ...base.filter((e: { channel: string }) => e.channel !== IPC.adeTaskReviewWorkingMark),
      { channel: IPC.adeTaskReviewWorkingMark, error: refusal },
    ],
    gitStream: GIT,
  });
  await page.locator(t('ade-review-window')).waitFor();
  await page
    .locator(`${t('review-working-tree')} ${t('file-tree-row')}`)
    .first()
    .click();
  const modified = page.locator(t('repo-diff-editor')).locator('.editor.modified');
  await expect(renderedLine(modified, 'C!')).toHaveCount(1, { timeout: 15_000 });
  const diffReads = () => calls(mock, IPC.adeTaskReviewWorkingDiff).length;
  const before = diffReads();
  await modified.getByTestId('review-hunk-mark').click();
  await expect(page.locator(t('repo-diff-mark-refused'))).toBeVisible();
  // The refusal re-reads the file, so text, hunks and hash come from one fresh read.
  await expect.poll(diffReads).toBeGreaterThan(before);
});

reviewTest('a refused list mark tells the user and reloads the list', async ({ relaunch }) => {
  const refusal = JSON.parse(
    contract<string>(SCENARIO, 'error:AdeTaskService.ReviewWorkingMark#changed'),
  ) as { code: string; message: string };
  const { window: page, control: mock } = await relaunch({
    control: [
      ...control().filter((e) => e.channel !== IPC.adeTaskReviewWorkingMark),
      { channel: IPC.adeTaskReviewWorkingMark, error: refusal },
    ],
    gitStream: GIT,
  });
  await page.locator(t('ade-review-window')).waitFor();
  const listReads = () => calls(mock, IPC.adeTaskReviewWorking).length;
  await expect.poll(listReads).toBeGreaterThan(0);
  const before = listReads();
  await page
    .locator(`${t('review-working-tree')} ${t('file-tree-row')}`)
    .first()
    .getByRole('checkbox')
    .click();
  await expect(page.locator(t('ade-review-files-mark-refused'))).toBeVisible();
  await expect.poll(listReads).toBeGreaterThan(before);
});

reviewTest(
  'stepping into the uncommitted section leaves one row selected',
  async ({ relaunch }) => {
    const { window: page } = await relaunch({ control: control(), gitStream: GIT });
    await page.locator(t('ade-review-window')).waitFor();
    const selected = (tree: string) =>
      page.locator(`${t(tree)} ${t('file-tree-row')}[aria-selected="true"]`);
    const next = page.locator(t('review-next-unreviewed'));
    await page
      .locator(`${t('review-files-tree')} ${t('file-tree-row')}`, { hasText: 'pending.ts' })
      .click();
    await expect(selected('review-files-tree')).toHaveCount(1);
    for (let i = 0; i < 6 && (await selected('review-working-tree').count()) === 0; i++) {
      await next.click();
    }
    await expect(selected('review-working-tree')).toHaveCount(1);
    await expect(selected('review-files-tree')).toHaveCount(0);
  },
);

reviewTest('a comment jump to an uncommitted file highlights its row', async ({ relaunch }) => {
  const { window: page } = await relaunch({
    control: control(listed.comments),
    gitStream: {
      ...GIT,
      extraResults: {
        ...GIT.extraResults,
        'review.comment.list': {
          at: 'a'.repeat(40),
          comments: listed.comments.map((c, i) => ({ ...c, id: i + 1 })),
        },
      },
    },
  });
  await page.locator(t('ade-review-window')).waitFor();
  const tree = page.locator(t('review-working-tree'));
  const selected = tree.locator(`${t('file-tree-row')}[aria-selected="true"]`);
  await expect(selected).toHaveCount(0);
  await page.locator(t('review-pane-comments')).click();
  await page
    .getByRole('button', { name: /^Open / })
    .first()
    .click();
  await expect(page.locator(t('repo-diff-uncommitted'))).toHaveText('Uncommitted');
  await page.locator(t('review-pane-files')).click();
  await expect(selected).toHaveCount(1);
  const [row, area] = await Promise.all([selected.boundingBox(), tree.boundingBox()]);
  if (!row || !area) throw new Error('no box');
  expect(row.y).toBeGreaterThanOrEqual(area.y - 1);
  expect(row.y + row.height).toBeLessThanOrEqual(area.y + area.height + 1);
});

reviewTest('the uncommitted section collapses and reopens', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: control(), gitStream: GIT });
  await page.locator(t('ade-review-window')).waitFor();
  const header = page.locator(t('review-working-header'));
  const committed = page.locator(t('review-files-tree'));
  await expect(header).toHaveAttribute('aria-expanded', 'true');
  await expect(page.locator(t('review-working-tree'))).toBeVisible();
  const before = await committed.boundingBox();
  await header.click();
  await expect(header).toHaveAttribute('aria-expanded', 'false');
  await expect(page.locator(t('review-working-tree'))).toHaveCount(0);
  await expect(committed).toBeVisible();
  // The header keeps its counts and the committed tree takes the freed height.
  await expect(header).toContainText('Uncommitted');
  await expect
    .poll(async () => (await committed.boundingBox())?.height ?? 0)
    .toBeGreaterThan(before?.height ?? Number.POSITIVE_INFINITY);
  await header.click();
  await expect(header).toHaveAttribute('aria-expanded', 'true');
  await expect(page.locator(t('review-working-tree'))).toBeVisible();
});

reviewTest(
  'stepping onto an uncommitted file reopens a collapsed section',
  async ({ relaunch }) => {
    const { window: page } = await relaunch({ control: control(), gitStream: GIT });
    await page.locator(t('ade-review-window')).waitFor();
    const header = page.locator(t('review-working-header'));
    await header.click();
    await expect(header).toHaveAttribute('aria-expanded', 'false');
    const selected = page.locator(
      `${t('review-working-tree')} ${t('file-tree-row')}[aria-selected="true"]`,
    );
    const next = page.locator(t('review-next-unreviewed'));
    await page
      .locator(`${t('review-files-tree')} ${t('file-tree-row')}`, { hasText: 'pending.ts' })
      .click();
    for (let i = 0; i < 6 && (await selected.count()) === 0; i++) {
      await next.click();
    }
    await expect(header).toHaveAttribute('aria-expanded', 'true');
    await expect(selected).toHaveCount(1);
  },
);

reviewTest(
  'stepping between uncommitted files reopens a section collapsed on the first',
  async ({ relaunch }) => {
    const second = 'other.txt';
    const first = working.files[0];
    if (!first) throw new Error('contract has no working file');
    const { window: page } = await relaunch({
      control: [
        ...control().filter((e) => e.channel !== IPC.adeTaskReviewWorking),
        {
          channel: IPC.adeTaskReviewWorking,
          response: {
            ...working,
            worktree: target.worktree,
            files: [...working.files, { ...first, path: second }],
          },
        },
      ],
      gitStream: GIT,
    });
    await page.locator(t('ade-review-window')).waitFor();
    const header = page.locator(t('review-working-header'));
    const rows = page.locator(`${t('review-working-tree')} ${t('file-tree-row')}`);
    await rows.first().click();
    await expect(rows.first()).toHaveAttribute('aria-selected', 'true');
    await header.click();
    await expect(header).toHaveAttribute('aria-expanded', 'false');
    // The cursor stays in the uncommitted section; stepping to its next file must reopen it.
    await page.locator(t('review-next-unreviewed')).click();
    await expect(header).toHaveAttribute('aria-expanded', 'true');
    await expect(rows.nth(1)).toHaveAttribute('aria-selected', 'true');
  },
);
