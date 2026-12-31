import {
  codicon,
  expect,
  part,
  reviewTest,
  scroll,
  settle,
  storedItem,
  style,
  test,
  type UiLocator,
  type UiPage,
  windowEvent,
} from './fixtures';
import { BAND_RGB, bandOfTask, emitAgentEvent, emitAgentSessions, openPlan } from './support/adeV2';
import { contract } from './support/contract';
import { gitStreamEmit, gitStreamParams, gitStreamRequests } from './support/gitStreamMock';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';
import { stubClipboard } from './support/logSpecs';
import { emitEvent } from './support/mockRuntime';
import {
  boxOf,
  change,
  diffLayout,
  GIT,
  HUNK_COMMENT,
  openDiffWindow,
  openHunkDiff,
  REVIEW_FILES,
  renderedLine,
  reviewControl,
  status,
  t,
  target,
  webAppRepoControl,
} from './support/reviewHunkDiff';
import { expectTaskWindowTitleBar } from './support/taskWindowTitleBar';
import { expectOn } from './support/toggleGroup';
import type { ControlSnapshot } from './support/types';

// A review window's agent terminal, announced through agent.sessions.
const agentTerminal = 'term-rv01';

async function openReview(
  relaunch: Parameters<Parameters<typeof reviewTest>[2]>[0]['relaunch'],
  extra: readonly ControlSnapshot[] = [],
  git: Record<string, unknown> = {},
): Promise<UiPage> {
  const { window: page } = await relaunch({
    control: reviewControl(extra),
    gitStream: { ...GIT, extraResults: { ...GIT.extraResults, ...git } },
  });
  await page.locator(t('ade-review-window')).waitFor();
  return page;
}

reviewTest('the title bar follows the task window structure', async ({ relaunch }) => {
  const page = await openReview(relaunch);
  await expectTaskWindowTitleBar(page, {
    kind: 'Review',
    icon: 'git-compare',
    banded: true,
    meta: true,
    actions: true,
  });
});

reviewTest('at 640px the facts clip and the actions stay', async ({ relaunch }) => {
  const page = await openReview(relaunch);
  await page.setViewportSize({ width: 640, height: 800 });
  const bar = page.locator(part('title-drag'));
  const { width, clientWidth } = await scroll(bar).read();
  expect(width <= clientWidth).toBe(true);
  const actions = await page.locator('[data-slot="window-actions"]').boundingBox();
  expect((actions?.x ?? 0) + (actions?.width ?? 0)).toBeLessThanOrEqual(640);
  await expect(page.locator(t('ade-review-title'))).toBeVisible();
});

reviewTest(
  'a review window boots two panes and the send bar for its branch',
  async ({ relaunch }) => {
    const page = await openReview(relaunch);
    await expect(page.locator(t('ade-review-branch'))).toHaveText('feat/billing-dashboard');
    await expect(page.locator(t('ade-review-base'))).toHaveText('Base main');
    await expect(page.locator(t('ade-review-left'))).toBeVisible();
    await expect(page.locator(t('ade-review-centre'))).toBeVisible();
    await expect(page.locator(t('ade-review-forward-bar'))).toBeVisible();
    await expect(page.locator(t('ade-review-empty'))).toBeVisible();
    const bar = page.locator(part('title-drag'));
    await expect(bar.locator(t('ade-review-header'))).toBeVisible();
    await expect(bar.locator(t('ade-review-title'))).toBeVisible();
    await expect(bar.locator(t('ade-review-branch'))).toBeVisible();
    expect((await bar.boundingBox())?.height).toBe(34);
    await expect(bar).toHaveCSS('padding-left', '84px');
    const band = page.locator(t('ade-task-band'));
    expect(BAND_RGB).toContain(await style(band, 'background-color'));
    await expect(bar).toHaveCSS('background-color', 'rgba(0, 0, 0, 0)');
    const [barBox, bandBox] = await Promise.all([bar.boundingBox(), band.boundingBox()]);
    expect(bandBox?.height).toBe(barBox?.height);
    await expect(page.locator(t('ade-task-line'))).toHaveCount(0);
    await expect(page.getByText('Review · ')).toHaveCount(0);
  },
);

test('any other window boots the normal workbench', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await expect(page.locator(t('ade-review-window'))).toHaveCount(0);
});

reviewTest('the files pane lists every changed file like the git module', async ({ relaunch }) => {
  const page = await openReview(relaunch);
  const left = page.locator(t('ade-review-left'));
  await expect(left).toContainText('pending.ts');
  await expect(left).toContainText('moved.ts');
  await expect(left).toContainText('done.ts');
  await expect(left.getByText('Needs review')).toHaveCount(0);
  const header = left.locator(t('review-committed-header'));
  await expect(header.locator(t('review-committed-changed-count'))).toHaveText(
    '1 changed since review',
  );
  const moved = left.locator(`${t('file-tree-row')}[data-review-state="changed"]`);
  await expect(moved).toContainText('moved.ts');
  await expect(moved.locator('[data-slot="status-dot"]')).toBeVisible();
});

reviewTest('the review toolbar toggles are icons inside the pane', async ({ relaunch }) => {
  const page = await openReview(relaunch);
  const pane = await boxOf(page.locator(t('ade-review-left')));
  for (const id of [
    'diff-mode-sinceReview',
    'diff-mode-range',
    'list-mode-tree',
    'list-mode-flat',
  ]) {
    const toggle = await boxOf(page.locator(t(`review-${id}`)));
    expect(toggle.x + toggle.width).toBeLessThanOrEqual(pane.x + pane.width);
    expect(toggle.width).toBeLessThan(toggle.height * 1.5);
  }
});

reviewTest("the left bar stays on the window's branch", async ({ relaunch }) => {
  const page = await openReview(relaunch);
  await expect(page.locator(t('review-branch-name'))).toHaveText('feat/billing-dashboard');
  await expect(page.locator(t('review-base-name'))).toHaveText('main');
  for (const id of ['review-back-button', 'review-swap-button', 'base-selector']) {
    await expect(page.locator(t(id))).toHaveCount(0);
  }
  await page.locator(t('review-pane-commits')).click();
  await page.locator(t('review-pane-files')).click();
  expect(await gitStreamRequests(page)).not.toContain('review.session.save');
});

reviewTest('review tabs wear the task band, not the repo colour', async ({ relaunch }) => {
  const page = await openPendingDiff(relaunch, {}, 'red');
  const tab = page.locator(`${t('ade-review-tabs')} [data-testid="tab"]`).first();
  await expect(tab).toBeVisible();
  await expect(tab).toHaveAttribute('data-hue', 'teal');
  await expect(tab).not.toHaveAttribute('data-color', 'red');
  const band = bandOfTask('T_bill');
  const paint = await style(tab, 'background-color');
  expect([band.rest, band.hover]).toContain(paint);
  const header = page.locator(t('ade-task-band'));
  expect(await style(header, 'background-color')).toBe(band.rest);
});

async function openPendingDiff(
  relaunch: Parameters<Parameters<typeof reviewTest>[2]>[0]['relaunch'],
  extraResults: Record<string, unknown> = {},
  repoColor = 'none',
): Promise<UiPage> {
  const { window: page } = await relaunch({
    control: reviewControl([...webAppRepoControl(repoColor)]),
    gitStream: {
      ...GIT,
      extraResults: {
        ...GIT.extraResults,
        'file.read': { kind: 'found', content: 'export const a = 1;\n' },
        ...extraResults,
        'review.snapshot': { kind: 'none', text: null, reviewedAtSha: null },
        'review.fileDiff': {
          path: 'src/pending.ts',
          deltaSource: 'noSnapshot',
          body: { kind: 'text', hunks: [] },
          reviewedRanges: [],
          lineCount: 1,
          reviewedAtSha: null,
        },
      },
    },
  });
  await page.locator(t('ade-review-window')).waitFor();
  await page
    .locator(`${t('review-files-tree')} ${t('file-tree-row')}`, { hasText: 'pending.ts' })
    .click();
  return page;
}

// Backend half: adeflow TestTaskFilesWindow and TestTaskFileGoToTarget.
reviewTest(
  'contract: the Files button opens the Files window of the review branch',
  async ({ relaunch }) => {
    const { window: page, control } = await relaunch({
      control: reviewControl([{ channel: IPC.adeTaskOpenFilesWindow, response: true }]),
      gitStream: GIT,
    });
    await page.locator(t('ade-review-window')).waitFor();
    await page.locator(t('ade-review-open-files')).click();
    await expect.poll(() => calls(control, IPC.adeTaskOpenFilesWindow)).toHaveLength(1);
    const sent = calls(control, IPC.adeTaskOpenFilesWindow)[0]?.args;
    expect(sent).toEqual({ branchId: target.branchId });
    expect(Object.keys(sent as object)).toEqual(
      Object.keys(contract('ade-task-files', 'args:AdeTaskService.OpenFilesWindow')),
    );
  },
);

reviewTest(
  'contract: go to file resolves in the review worktree and opens it in its Files window',
  async ({ relaunch }) => {
    const live = contract<{ hunks: unknown[] }>('ade-review-open', 'goToTarget');
    const { window: page, control } = await relaunch({
      control: reviewControl([
        ...webAppRepoControl(),
        { channel: IPC.adeTaskFileGoToTarget, response: live },
        { channel: IPC.adeTaskOpenFilesWindow, response: true },
      ]),
      gitStream: {
        ...GIT,
        extraResults: {
          ...GIT.extraResults,
          'file.read': { kind: 'found', content: 'export const a = 1;\n' },
          'review.snapshot': { kind: 'none', text: null, reviewedAtSha: null },
          'review.fileDiff': {
            path: 'src/pending.ts',
            deltaSource: 'noSnapshot',
            body: { kind: 'text', hunks: [] },
            reviewedRanges: [],
            lineCount: 1,
            reviewedAtSha: null,
          },
        },
      },
    });
    await page.locator(t('ade-review-window')).waitFor();
    await page
      .locator(`${t('review-files-tree')} ${t('file-tree-row')}`, { hasText: 'pending.ts' })
      .click();
    await page.locator(t('repo-diff-go-to-file')).click();
    await expect.poll(() => calls(control, IPC.adeTaskFileGoToTarget)).toHaveLength(1);
    const asked = calls(control, IPC.adeTaskFileGoToTarget)[0]?.args as Record<string, string>;
    expect(asked).toEqual({
      branchId: target.branchId,
      rev: REVIEW_FILES.branchTip,
      path: 'src/pending.ts',
    });
    expect(Object.keys(asked).sort()).toEqual(
      Object.keys(contract('ade-review-open', 'args:AdeTaskService.TaskFileGoToTarget')).sort(),
    );
    await expect.poll(() => calls(control, IPC.adeTaskOpenFilesWindow)).toHaveLength(1);
    const opened = calls(control, IPC.adeTaskOpenFilesWindow)[0]?.args as {
      branchId: string;
      path: string;
      line: number;
    };
    expect(opened.branchId).toBe(target.branchId);
    expect(opened.path).toBe('src/pending.ts');
    expect(opened.line).toBeGreaterThanOrEqual(1);
    expect(Object.keys(opened).sort()).toEqual(
      Object.keys(contract('ade-task-files', 'args:AdeTaskService.OpenFilesWindow#path')).sort(),
    );
    expect(live.hunks).toHaveLength(1);
    // The main checkout's git stream is not asked: the window's worktree answers.
    expect(await gitStreamRequests(page)).not.toContain('file.goToTarget');
  },
);

reviewTest(
  'go to file with a path outside the worktree is refused and opens no window',
  async ({ relaunch }) => {
    const { window: page, control } = await relaunch({
      control: reviewControl([
        ...webAppRepoControl(),
        {
          channel: IPC.adeTaskFileGoToTarget,
          error: { code: 'E_BAD_REQUEST', message: 'path escapes the worktree' },
        },
        { channel: IPC.adeTaskOpenFilesWindow, response: true },
      ]),
      gitStream: {
        ...GIT,
        extraResults: {
          ...GIT.extraResults,
          'file.read': { kind: 'found', content: 'export const a = 1;\n' },
          'review.snapshot': { kind: 'none', text: null, reviewedAtSha: null },
          'review.fileDiff': {
            path: 'src/pending.ts',
            deltaSource: 'noSnapshot',
            body: { kind: 'text', hunks: [] },
            reviewedRanges: [],
            lineCount: 1,
            reviewedAtSha: null,
          },
        },
      },
    });
    await page.locator(t('ade-review-window')).waitFor();
    await page
      .locator(`${t('review-files-tree')} ${t('file-tree-row')}`, { hasText: 'pending.ts' })
      .click();
    await page.locator(t('repo-diff-go-to-file')).click();
    await expect.poll(() => calls(control, IPC.adeTaskFileGoToTarget)).toHaveLength(1);
    await expect(page.locator(t('ade-review-window'))).toBeVisible();
    expect(calls(control, IPC.adeTaskOpenFilesWindow)).toHaveLength(0);
  },
);

reviewTest('a review diff opens side by side', async ({ relaunch }) => {
  const page = await openPendingDiff(relaunch);
  const editor = page.locator(t('repo-diff-editor'));
  await expect(editor.locator(`${part('diff-editor')} ${part('diff-original')}`)).toBeVisible();
  const width = await editor
    .locator(`${part('diff-editor')} ${part('diff-original')}`)
    .boundingBox()
    .then((b) => b?.width ?? Number.NaN);
  expect(width).toBeGreaterThan(100);
});

// Backend half: gitflow TestBlameLineAtRevision. The modified side of a committed diff is the
// target revision.
reviewTest(
  'contract: a review diff blames the modified side at the branch tip',
  async ({ relaunch }) => {
    const blame = {
      ...contract<{ author: string }>('git-blame', 'git:blame.line#rev-line-3'),
      sha: 'e'.repeat(40),
      authorTimeSeconds: 1_700_000_000,
    };
    const page = await openPendingDiff(relaunch, {
      'blame.line': blame,
      'file.read': { kind: 'found', content: 'export const a = 1;\nexport const b = 2;\n' },
    });
    const modified = page.locator(
      `${t('repo-diff-editor')} ${part('diff-modified')} ${part('editor-lines')}`,
    );
    await expect(modified).toContainText('export const b = 2;');
    await modified.locator(part('editor-line')).filter({ hasText: 'export const a = 1;' }).click();
    await page.keyboard.press('ArrowDown');

    await expect(page.locator(part('editor-blame'))).toContainText(blame.author);
    await expect
      .poll(async () => await gitStreamParams(page, 'blame.line'))
      .toContainEqual({
        repoId: target.gitRepoId,
        path: 'src/pending.ts',
        line: 2,
        rev: REVIEW_FILES.branchTip,
      });
  },
);

reviewTest('a review diff shows only the hunk and the commented line', async ({ relaunch }) => {
  const { modified } = await openHunkDiff(relaunch);
  const lines = modified.locator(`${part('editor-lines')} ${part('editor-line')}`);
  const rendered = (text: string) =>
    lines.filter({ hasText: new RegExp(`^\\s*${text.replace(' ', '\\s')}$`) });

  await expect(rendered('CHANGED 100')).toHaveCount(1, { timeout: 15_000 });
  for (const n of [97, 98, 99, 101, 102, 103, 12]) {
    await expect(rendered(`line ${n}`)).toHaveCount(1);
  }
  await expect(modified.locator(part('review-line-number-comment'))).toHaveCount(1);
  for (const n of [50, 150]) await expect(rendered(`line ${n}`)).toHaveCount(0);
  expect(await lines.count()).toBeLessThan(40);
  const placeholders = modified.locator(part('diff-hidden-lines'));
  await expect(placeholders).toHaveCount(2);

  const before = await lines.count();
  await placeholders
    .last()
    .locator(`${part('diff-hidden-link')}`)
    .first()
    .click();
  await expect.poll(() => lines.count()).toBeGreaterThan(before);
});

reviewTest(
  'the review gutter has no glyph margin and a hunk row holds the mark',
  async ({ relaunch }) => {
    const { page, modified } = await openHunkDiff(relaunch);
    const original = page.locator(t('repo-diff-editor')).locator(`${part('diff-original')}`);
    await expect(renderedLine(modified, 'CHANGED 100')).toHaveCount(1, { timeout: 15_000 });
    for (const pane of [original, modified]) {
      const margin = pane.locator(`${part('editor-glyph-margin')}`);
      expect((await margin.count()) === 0 || (await boxOf(margin)).width === 0).toBe(true);
    }
    const mark = modified.getByTestId('review-hunk-mark');
    await expect(mark).toHaveAttribute('data-review', 'actionable');
    const markBox = await boxOf(mark);
    const line99 = await boxOf(renderedLine(modified, 'line 99'));
    const changed = await boxOf(renderedLine(modified, 'CHANGED 100'));
    expect(markBox.y).toBeGreaterThan(line99.y);
    expect(markBox.y + markBox.height).toBeLessThanOrEqual(changed.y + 2);
    expect(changed.y - line99.y).toBeGreaterThan(line99.height + 8);
    expect((await boxOf(renderedLine(original, 'line 100'))).y).toBe(changed.y);

    await mark.click();
    await expect
      .poll(async () => (await gitStreamParams(page, 'review.mark')).length)
      .toBeGreaterThan(0);
    expect((await gitStreamParams(page, 'review.mark'))[0]).toMatchObject({
      path: 'src/pending.ts',
      reviewed: true,
    });
  },
);

reviewTest('the hunk row stays above the deleted lines inline', async ({ relaunch }) => {
  const { page, modified } = await openHunkDiff(relaunch);
  await expect(renderedLine(modified, 'CHANGED 100')).toHaveCount(1, { timeout: 15_000 });
  await page.locator(t('repo-diff-layout-inline')).click();
  const mark = page.getByTestId('review-hunk-mark');
  await expect(mark).toBeVisible();
  const markBox = await boxOf(mark);
  const deleted = await boxOf(
    page.locator(`${part('editor-lines')}${part('diff-line-delete')} ${part('editor-line')}`),
  );
  expect(markBox.y + markBox.height).toBeLessThanOrEqual(deleted.y + 2);
  expect(markBox.y).toBeGreaterThan((await boxOf(renderedLine(modified, 'line 99'))).y);
});

reviewTest(
  'the add mark replaces the hovered line number and opens the composer',
  async ({ relaunch }) => {
    const { page, modified } = await openHunkDiff(relaunch, { comments: [] });
    const line = renderedLine(modified, 'CHANGED 100');
    await expect(line).toHaveCount(1, { timeout: 15_000 });
    const number = modified.locator(part('editor-line-numbers')).filter({ hasText: /^100$/ });
    const before = await boxOf(number);
    const contentLeft = (await boxOf(modified.locator(part('editor-lines')))).x;

    await line.hover();
    const add = modified.locator(part('review-line-number-added'));
    await expect(add).toHaveCount(1);
    expect(await style(add, 'color')).toBe('rgba(0, 0, 0, 0)');
    expect(await boxOf(add)).toEqual(before);
    expect((await boxOf(modified.locator(part('editor-lines')))).x).toBe(contentLeft);

    await add.click();
    const thread = page.locator(t('review-thread'));
    await expect(thread).toBeVisible();
    await expect(thread.getByTestId('review-thread-input')).toBeFocused();
    await page.mouse.move(0, 0);
    await expect(modified.locator(part('review-line-number-added'))).toHaveCount(0);
  },
);

reviewTest('a commented line number is tinted and opens its thread', async ({ relaunch }) => {
  const { page, modified } = await openHunkDiff(relaunch);
  await expect(modified.locator(part('review-line-number-comment'))).toHaveText('12', {
    timeout: 15_000,
  });
  await modified.locator(part('review-line-number-comment')).click();
  const thread = page.locator(t('review-thread'));
  await expect(thread.getByTestId('review-thread-body')).toHaveText('Why this?');
  await expect(thread.getByTestId('review-thread-kind-chip')).toHaveText('Change');
  await thread.getByRole('button', { name: 'Close' }).click();
  await expect(thread).toHaveCount(0);
});

reviewTest('a folder checkbox marks every file under it', async ({ relaunch }) => {
  const marked = contract<{ results: { path: string; review: object }[] }>(
    'git-review-folder',
    'git:review.markMany#mark',
  );
  const fullReview = marked.results[0]?.review ?? {};
  const noneReview = { kind: 'none', changedSinceReview: false };
  const result = (reviewed: boolean, paths: string[]) => ({
    results: paths.map((path) => ({ path, review: reviewed ? fullReview : noneReview })),
  });
  const all = ['src/pending.ts', 'src/done.ts', 'src/moved.ts'];
  const { window: mixed } = await relaunch({
    control: reviewControl(),
    gitStream: {
      ...GIT,
      extraResults: {
        ...GIT.extraResults,
        'review.markMany': {
          __sequence: [result(true, ['src/moved.ts', 'src/pending.ts']), result(false, all)],
        },
      },
    },
  });
  await mixed.locator(t('ade-review-window')).waitFor();
  const tree = mixed.locator(t('review-files-tree'));
  const folder = tree.locator(t('review-folder-check'));
  const files = tree.locator(`${t('file-tree-row')} [role="checkbox"]`);
  await expect(folder).toHaveAttribute('aria-checked', 'mixed');
  await expect(folder.locator(`${part('checkbox-mixed-mark')}`)).toBeVisible();
  await expect(mixed.locator(`[data-slot="checkbox"] ${codicon('check')}`)).toHaveCount(0);

  await folder.click();
  await expect(folder).toHaveAttribute('aria-checked', 'true');
  await expect(files).toHaveCount(4);
  for (const i of [0, 1, 2, 3]) await expect(files.nth(i)).toHaveAttribute('aria-checked', 'true');

  await folder.click();
  await expect(folder).toHaveAttribute('aria-checked', 'false');
  const params = (await gitStreamParams(mixed, 'review.markMany')) as {
    paths: string[];
    reviewed: boolean;
  }[];
  expect(params.map((p) => [p.paths, p.reviewed])).toEqual([
    [['src/moved.ts', 'src/pending.ts'], true],
    [['src/done.ts', 'src/moved.ts', 'src/pending.ts'], false],
  ]);
});

reviewTest('next and previous change walk hunks and cross files', async ({ relaunch }) => {
  const read = (file: 'a' | 'b', side: 'left' | 'right') =>
    contract('git-review-nav', `git:file.read#${file}-${side}`);
  const page = await openDiffWindow(relaunch, ['src/a.txt', 'src/b.txt'], {
    'file.read': {
      __sequence: [
        read('a', 'left'),
        read('a', 'right'),
        read('b', 'left'),
        read('b', 'right'),
        read('a', 'left'),
        read('a', 'right'),
      ],
    },
  });
  await page
    .locator(`${t('review-files-tree')} ${t('file-tree-row')}`, { hasText: 'a.txt' })
    .click();
  const modified = page.locator(t('repo-diff-editor')).locator(part('diff-modified'));
  const active = modified.locator(`${part('editor-line-number-active')}`);
  const next = page.locator(t('repo-diff-next-change'));
  const previous = page.locator(t('repo-diff-prev-change'));
  await expect(modified.locator(part('editor-lines'))).toContainText('CHANGED 20');
  await expect(previous).toBeDisabled();

  await next.click();
  await expect(active).toHaveText('20');
  await next.click();
  await expect(active).toHaveText('150');
  await next.click();
  await expect(modified.locator(part('editor-lines'))).toContainText('CHANGED 60');
  await expect(active).toHaveText('60');
  await expect(next).toBeDisabled();

  await previous.click();
  await expect(modified.locator(part('editor-lines'))).toContainText('CHANGED 150');
  await expect(active).toHaveText('150');
  await previous.click();
  await expect(active).toHaveText('20');
  await expect(previous).toBeDisabled();
});

reviewTest('the diff layout toggle switches to inline and persists', async ({ relaunch }) => {
  const page = await openDiffWindow(relaunch, ['src/a.txt'], {
    'file.read': {
      __sequence: [
        contract('git-review-nav', 'git:file.read#a-left'),
        contract('git-review-nav', 'git:file.read#a-right'),
      ],
    },
  });
  const open = () =>
    page.locator(`${t('review-files-tree')} ${t('file-tree-row')}`, { hasText: 'a.txt' }).click();
  const diff = page.locator(t('repo-diff-editor')).locator(part('diff-editor'));
  await open();
  await expect.poll(() => diffLayout(diff)).toBe('side-by-side');

  await page.locator(t('repo-diff-layout-inline')).click();
  await expect.poll(() => diffLayout(diff)).toBe('inline');
  await expectOn(page.locator(t('repo-diff-layout-inline')));
  expect(await storedItem(page, 'kira.repo.diffLayout')).toBe('inline');

  await page.reload();
  await page.locator(t('ade-review-window')).waitFor();
  await open();
  await expect.poll(() => diffLayout(diff)).toBe('inline');

  await page.locator(t('repo-diff-layout-side-by-side')).click();
  await expect.poll(() => diffLayout(diff)).toBe('side-by-side');
});

const working = contract<{ files: object[]; head: string; worktree: string }>(
  'ade-review-working',
  'AdeTaskService.ReviewWorking',
);
const workingResponse = { ...working, worktree: target.worktree };
const workingDiff = contract<{ path: string; worktree: object }>(
  'ade-review-working',
  'AdeTaskService.ReviewWorkingDiff',
);
const withWorking = [
  { channel: IPC.adeTaskReviewWorking, response: workingResponse },
  { channel: IPC.adeTaskReviewWorkingDiff, response: workingDiff },
];

// Contract ade-review-working, backend half: adeflow TestReviewWorking.
reviewTest('a new commit reloads the files pane', async ({ relaunch }) => {
  const page = await openReview(relaunch);
  const loads = async () => (await gitStreamRequests(page)).filter((r) => r === 'review.files');
  await expect.poll(async () => (await loads()).length).toBeGreaterThan(0);
  const before = (await loads()).length;
  await gitStreamEmit(page, 'repo.changed', {
    repoId: target.gitRepoId,
    kind: 'refsChanged',
  });
  await expect.poll(async () => (await loads()).length).toBeGreaterThan(before);
});

reviewTest('uncommitted changes sit in their own section', async ({ relaunch }) => {
  const page = await openReview(relaunch, withWorking);
  const section = page.locator(t('review-working'));
  await expect(section.locator(t('file-tree-row'))).toHaveCount(working.files.length);
  await expect(section.locator(t('file-tree-row'), { hasText: 'keep.txt' })).toBeVisible();
  await expect(page.locator(t('review-files-tree'))).not.toContainText('keep.txt');
  await expect(page.locator(t('ade-review-uncommitted'))).toHaveText(
    `${working.files.length} uncommitted`,
  );
  await expect(section.getByRole('checkbox')).toHaveCount(working.files.length);
  await expect(section.getByRole('checkbox', { checked: true })).toHaveCount(0);
});

reviewTest('no uncommitted section for a clean worktree', async ({ relaunch }) => {
  const page = await openReview(relaunch);
  await expect(page.locator(t('review-working'))).toHaveCount(0);
  await expect(page.locator(t('ade-review-uncommitted'))).toHaveCount(0);
});

reviewTest('an uncommitted file opens a worktree diff', async ({ relaunch }) => {
  const { window: page, control } = await relaunch({
    control: reviewControl([
      ...withWorking,
      // The diff's review layer reads the file's hunks and comments.
      {
        channel: IPC.adeTaskReviewWorkingFile,
        response: {
          path: 'keep.txt',
          body: { kind: 'text', hunks: [] },
          reviewedRanges: [],
          lineCount: 0,
          contentKind: 'text',
        },
      },
      { channel: IPC.adeTaskReviewWorkingComments, response: { comments: [] } },
      { channel: IPC.adeTaskReviewWorkingMark, response: { files: [] } },
      ...webAppRepoControl(),
    ]),
    gitStream: GIT,
  });
  await page.locator(t('ade-review-window')).waitFor();
  const row = page.locator(`${t('review-working-tree')} ${t('file-tree-row')}`, {
    hasText: 'keep.txt',
  });
  await row.click();
  await expect
    .poll(() => calls(control, IPC.adeTaskReviewWorkingDiff).map((c) => c.args))
    .toContainEqual({ branchId: target.branchId, path: 'keep.txt' });
  const modified = page.locator(t('repo-diff-editor')).locator(part('diff-modified'));
  await expect(modified).toContainText('unstaged edit');

  // A comment being typed outlives a reread of the diff.
  await renderedLine(modified, 'unstaged edit').hover();
  await modified.locator(part('review-line-number-added')).click();
  const input = page.locator(t('review-thread')).getByTestId('review-thread-input');
  await input.fill('half typed');
  control.respond(IPC.adeTaskReviewWorkingDiff, {
    ...workingDiff,
    worktree: { ...workingDiff.worktree, text: 'keep.txt\nunstaged edit\nlater edit\n' },
  });
  await row.getByRole('checkbox').click();
  await expect(modified).toContainText('later edit');
  await expect(input).toHaveValue('half typed');
});

reviewTest(
  'agent activity in the worktree refreshes the uncommitted list',
  async ({ relaunch }) => {
    const { window: page, control } = await relaunch({
      control: reviewControl(withWorking),
      gitStream: GIT,
    });
    await page.locator(t('ade-review-window')).waitFor();
    const reads = () => calls(control, IPC.adeTaskReviewWorking).length;
    await expect.poll(reads).toBeGreaterThan(0);
    const before = reads();
    await emitAgentEvent(page, agentTerminal, 'PostToolUse', `${target.worktree}/src`);
    await expect.poll(reads).toBeGreaterThan(before);
    const after = reads();
    await emitAgentEvent(page, agentTerminal, 'PostToolUse', '/tmp/elsewhere');
    await emitAgentEvent(page, agentTerminal, 'PostToolUse', `${target.worktree}/src`);
    await expect.poll(reads).toBeGreaterThan(after);
    expect(reads()).toBe(after + 1);
  },
);

reviewTest(
  'a board push that leaves the branch alone does not re-read the uncommitted list',
  async ({ relaunch }) => {
    const { window: page, control } = await relaunch({
      control: reviewControl(withWorking),
      gitStream: GIT,
    });
    await page.locator(t('ade-review-window')).waitFor();
    const reads = () => calls(control, IPC.adeTaskReviewWorking).length;
    await expect.poll(reads).toBeGreaterThan(0);
    const before = reads();
    await emitEvent(page, IPC.adeTaskBoardChanged, null);
    await settle(page, 'a board push must not refetch the working list', 600);
    expect(reads()).toBe(before);
  },
);

reviewTest('a file already marked reviewed still opens its diff', async ({ relaunch }) => {
  const { window: page } = await relaunch({
    control: reviewControl([...webAppRepoControl()]),
    gitStream: {
      ...GIT,
      extraResults: {
        ...GIT.extraResults,
        'file.read': { kind: 'found', content: 'export const a = 1;\n' },
        'review.snapshot': { kind: 'none', text: null, reviewedAtSha: null },
        'review.fileDiff': {
          path: 'src/done.ts',
          deltaSource: 'noSnapshot',
          body: { kind: 'text', hunks: [] },
          reviewedRanges: [],
          lineCount: 1,
          reviewedAtSha: null,
        },
      },
    },
  });
  await page.locator(t('ade-review-window')).waitFor();
  await page
    .locator(`${t('review-files-tree')} ${t('file-tree-row')}`, {
      hasText: 'done.ts',
    })
    .click();
  const editor = page.locator(t('repo-diff-editor'));
  await expect(editor.locator(`${part('diff-editor')} ${part('diff-original')}`)).toBeVisible();
  await expect(editor.locator(`${part('diff-editor')} ${part('diff-modified')}`)).toBeVisible();
});

const openComment = (id: number, state: 'open' | 'addressed' = 'open') => ({
  id: String(id),
  path: 'src/billing.ts',
  range: { start: 10 * id, end: 10 * id },
  body: `Comment ${id}`,
  anchor: 'exact',
  anchorSha: 'a'.repeat(40),
  createdAt: 1_790_036_500_000,
  kind: 'change',
  state,
  replies: [],
  sentAt: null,
  origin: 'user',
});

async function openForward(
  relaunch: Parameters<Parameters<typeof reviewTest>[2]>[0]['relaunch'],
  comments: readonly unknown[] | { readonly __sequence: readonly unknown[] },
  extra: readonly ControlSnapshot[] = [],
): Promise<{ page: UiPage; control: { log(): { channel: string; args?: unknown }[] } }> {
  const { window: page, control } = await relaunch({
    control: reviewControl(extra),
    gitStream: {
      ...GIT,
      extraResults: {
        ...GIT.extraResults,
        'review.comment.setState': { changed: true },
        'review.comment.list': Array.isArray(comments)
          ? { at: 'a'.repeat(40), comments }
          : comments,
      },
    },
  });
  await page.locator(t('ade-review-window')).waitFor();
  await emitAgentSessions(page, [agentTerminal]);
  return { page, control };
}

// Contract ade-review-forward, backend half: adeflow TestReviewForwardComments.
reviewTest('contract: forward review comments', async ({ relaunch }) => {
  const args = contract<{ branchId: string; approve: boolean }>(
    'ade-review-forward',
    'args:AdeTaskService.ForwardReviewComments',
  );
  const result = contract<{ count: number }>(
    'ade-review-forward',
    'AdeTaskService.ForwardReviewComments',
  );
  const addressed = openComment(3, 'addressed');
  const forwardedList = contract<{ at: string; comments: readonly unknown[] }>(
    'ade-review-forward',
    'git:review.comment.list#forwarded',
  );
  const { page, control } = await openForward(
    relaunch,
    {
      __sequence: [
        { at: 'a'.repeat(40), comments: [openComment(1), openComment(2), addressed] },
        { at: 'a'.repeat(40), comments: forwardedList.comments },
      ],
    },
    [{ channel: IPC.adeTaskForwardReviewComments, response: result }],
  );
  const button = page.locator(t('ade-review-forward'));
  await expect(button).toHaveText('Send to the orchestrator · 2');
  await expect(button).toBeEnabled();
  await button.click();
  const forwarded = () =>
    control.log().filter((e) => e.channel === IPC.adeTaskForwardReviewComments);
  await expect.poll(forwarded).toHaveLength(1);
  expect(Object.keys(args).sort()).toEqual(Object.keys(forwarded()[0]?.args as object).sort());
  expect(forwarded()[0]?.args).toEqual({ branchId: target.branchId, approve: false });
  await expect(button).toHaveText('Send to the orchestrator · 0');
  // A sent comment stays.
  await page.locator(t('review-pane-comments')).click();
  const chips = page.locator(t('review-comment-chips'));
  await expect(chips).toHaveCount(2);
  await expect(chips.nth(0)).toHaveText(/ · Sent$/);
});

// Contract ade-review-threads, backend half: adeflow TestReviewCommentThreads.
reviewTest(
  'contract: agent replies answer and resolve comments, and a reopened one goes out again',
  async ({ relaunch }) => {
    type Entry = Record<string, unknown> & { id: string };
    const replied = contract<{ comments: Entry[] }>(
      'ade-review-threads',
      'git:review.comment.list#replied',
    ).comments;
    const at = 'a'.repeat(40);
    const sent = replied.map((c) => ({ ...c, state: 'open', replies: [], sentAt: 1 }));
    const reopened = replied.map((c) => (c.id === '3' ? { ...c, state: 'open', sentAt: null } : c));
    const { page } = await openForward(relaunch, {
      __sequence: [
        { at, comments: sent },
        {
          __afterCall: {
            method: 'review.comment.setState',
            before: { at, comments: replied },
            after: { at, comments: reopened },
          },
        },
      ],
    });
    const send = page.locator(t('ade-review-forward'));
    await expect(send).toHaveText('Send to the orchestrator · 0');
    await emitEvent(page, IPC.adeTaskReviewChanged, {
      taskId: '',
      branchId: target.branchId,
    });
    await expect(send).toHaveText('Send to the orchestrator · 1');

    await page.locator(t('review-pane-comments')).click();
    const chips = page.locator(t('review-comment-chips'));
    await expect(chips).toHaveText(['Change · Open', 'Question · Answered']);
    await expect(page.locator(t('review-comment-reply'))).toHaveText([
      /Agent.*Renamed it\./,
      /Agent.*Retries cover a flaky net\./,
    ]);
    const resolved = page.locator(t('review-comments-resolved'));
    await expect(resolved).toContainText('Resolved · 2');
    await resolved.click();
    await expect(chips).toHaveCount(4);
    await expect(chips.nth(2)).toHaveText('Change · Resolved');

    await page.locator(t('review-comment-state-3')).click();
    await expect
      .poll(() => gitStreamParams(page, 'review.comment.setState'))
      .toEqual([expect.objectContaining({ id: '3', state: 'open' })]);
    await expect(send).toHaveText('Send to the orchestrator · 2');
  },
);

reviewTest(
  'a line shows its unsettled comment, and the owner replies under it',
  async ({ relaunch }) => {
    const answered = {
      ...HUNK_COMMENT,
      sentAt: 1,
      replies: [{ id: 'r1', author: 'agent', body: 'It is the retry path.', at: 1 }],
    };
    const settled = { ...HUNK_COMMENT, id: '2', body: 'Old note.', state: 'addressed' };
    const { page, modified } = await openHunkDiff(relaunch, {
      comments: [answered, settled],
      extraResults: { 'review.comment.reply': { comment: answered } },
    });
    const numbers = modified.locator(part('review-line-number-comment'));
    await expect(numbers).toHaveText('12', { timeout: 15_000 });
    await numbers.click();
    const thread = page.locator(t('review-thread'));
    await expect(thread.getByTestId('review-thread-body')).toHaveText('Why this?');
    await expect(thread.getByTestId('review-thread-state-chip')).toHaveText('Answered');
    const reply = thread.getByTestId('review-thread-reply');
    await expect(reply).toHaveText(/Agent.*It is the retry path\./);
    await expect(reply).toHaveAttribute('data-author', 'agent');

    await thread.getByTestId('review-thread-reply-open').click();
    await expect(thread.getByTestId('review-thread-kind-question')).toHaveCount(0);
    const input = thread.getByTestId('review-thread-input');
    await expect(input).toBeFocused();
    await input.fill('Then test it');
    await thread.getByTestId('review-thread-send').click();
    await expect
      .poll(() => gitStreamParams(page, 'review.comment.reply'))
      .toEqual([expect.objectContaining({ id: '1', body: 'Then test it' })]);
    await expect(thread.getByTestId('review-thread-body')).toHaveText('Why this?');
  },
);

// Contract ade-review-forward, backend half: adeflow TestReviewForwardComments.
reviewTest(
  'contract: copy puts the forwarded message on the clipboard and sends nothing',
  async ({ relaunch }) => {
    const result = contract<{ text: string }>(
      'ade-review-forward',
      'AdeTaskService.ReviewForwardText',
    );
    const { page, control } = await openForward(
      relaunch,
      [openComment(1), openComment(2)],
      [{ channel: IPC.adeTaskReviewForwardText, response: result }],
    );
    const written = await stubClipboard(page);
    const button = page.locator(t('ade-review-copy'));
    await expect(button).toBeEnabled();
    await button.click();
    await expect(button).toHaveText('Copied');
    await expect.poll(written).toEqual([result.text]);
    const calls = (channel: string) => control.log().filter((e) => e.channel === channel);
    expect(calls(IPC.adeTaskReviewForwardText)).toHaveLength(1);
    expect(calls(IPC.adeTaskForwardReviewComments)).toHaveLength(0);
  },
);

reviewTest('copy is disabled with no open comment', async ({ relaunch }) => {
  const { page } = await openForward(relaunch, [openComment(1, 'addressed')]);
  await expect(page.locator(t('ade-review-copy'))).toBeDisabled();
});

reviewTest('send is disabled with nothing open; approve still works', async ({ relaunch }) => {
  const { page, control } = await openForward(
    relaunch,
    [openComment(1, 'addressed')],
    [{ channel: IPC.adeTaskForwardReviewComments, response: { count: 0 } }],
  );
  await expect(page.locator(t('ade-review-forward'))).toBeDisabled();
  await expect(page.locator(t('ade-review-forward'))).toHaveText('Send to the orchestrator · 0');
  await page.locator(t('ade-review-approve')).click();
  await expect
    .poll(() =>
      control
        .log()
        .filter((e) => e.channel === IPC.adeTaskForwardReviewComments)
        .map((e) => e.args),
    )
    .toEqual([{ branchId: target.branchId, approve: true }]);
});

reviewTest(
  'dragging a pane handle stores the dragged width; a click stores none',
  async ({ relaunch }) => {
    const page = await openReview(relaunch);
    const left = page.locator(t('ade-review-left'));
    const handle = page.locator(t('ade-panel-resize-handle')).first();
    const start = (await left.boundingBox())?.width ?? 0;
    const box = await handle.boundingBox();
    if (!box) throw new Error('no handle');
    const x = box.x + box.width / 2;
    const y = box.y + 200;
    const stored = () => storedItem(page, 'kira.ade.review.leftWidth');
    await page.mouse.click(x, y);
    expect(await stored()).toBeNull();
    await page.mouse.move(x, y);
    await page.mouse.down();
    await page.mouse.move(x + 60, y, { steps: 6 });
    await page.mouse.up();
    await expect.poll(stored).toBe(String(Math.round(start + 60)));
  },
);

reviewTest('arrow keys on a pane handle resize and store the left width', async ({ relaunch }) => {
  const page = await openReview(relaunch);
  const left = page.locator(t('ade-review-left'));
  const handle = page.locator(t('ade-panel-resize-handle')).first();
  const start = (await left.boundingBox())?.width ?? 0;
  await handle.focus();
  await page.keyboard.press('ArrowRight');
  await expect.poll(async () => (await left.boundingBox())?.width ?? 0).toBeGreaterThan(start);
  const stored = await storedItem(page, 'kira.ade.review.leftWidth');
  expect(Number(stored)).toBeGreaterThan(start);
});

const ACTIONS = 'ade-review-actions';
const actionsGit = (own = false, state = '') => ({
  'changeRequest.reviewState': contract(
    ACTIONS,
    `git:changeRequest.reviewState${own ? '#own' : state}`,
  ),
  'changeRequest.submitReview': contract(
    ACTIONS,
    `git:changeRequest.submitReview${own ? '#own' : ''}`,
  ),
  'changeRequest.comment': contract(ACTIONS, 'git:changeRequest.comment'),
});
const actionsHead = (contract(ACTIONS, 'git:changeRequest.reviewState') as { headSha: string })
  .headSha;
const staleHead = (contract(ACTIONS, 'git:changeRequest.reviewState#stale') as { headSha: string })
  .headSha;

reviewTest('contract: approving a change request submits the review', async ({ relaunch }) => {
  const page = await openReview(relaunch, [], actionsGit());
  await page.locator(t('ade-review-actions-trigger')).click();
  await page.locator(t('ade-review-action-approve')).click();
  await expect(page.getByRole('dialog')).toContainText('Approve MR #7');
  await page.locator(t('ade-review-submit-body')).fill('LGTM');
  await page.locator(t('ade-review-submit')).click();
  await expect(page.locator(t('ade-review-posted'))).toContainText('Review submitted');
  expect(await gitStreamParams(page, 'changeRequest.submitReview')).toEqual([
    { repoId: target.gitRepoId, number: 7, event: 'approve', body: 'LGTM', headSha: actionsHead },
  ]);
});

// Contract ade-review-actions, backend half: githostflow TestChangeRequestReviewActions.
reviewTest(
  'contract: the title bar shows the local branch at the host head',
  async ({ relaunch }) => {
    const page = await openReview(relaunch, [], actionsGit());
    const badge = page.locator(t('ade-review-head'));
    await expect(badge).toHaveAttribute('data-head', 'current');
    await expect(badge).toHaveText('At MR head');
    await badge.focus();
    await expect(page.locator('[data-slot="tooltip-content"]').first()).toContainText(
      actionsHead.slice(0, 7),
    );
  },
);

reviewTest(
  'contract: the title bar flags a stale head and the dialog agrees',
  async ({ relaunch }) => {
    const page = await openReview(relaunch, [], actionsGit(false, '#stale'));
    const badge = page.locator(t('ade-review-head'));
    await expect(badge).toHaveAttribute('data-head', 'stale');
    await expect(badge).toHaveText('Stale');
    await badge.focus();
    const tip = page.locator('[data-slot="tooltip-content"]').first();
    await expect(tip).toContainText('is not at the MR head');
    await expect(tip).toContainText(actionsHead.slice(0, 7));
    await expect(tip).toContainText(staleHead.slice(0, 7));
    await page.locator(t('ade-review-actions-trigger')).click();
    await page.locator(t('ade-review-action-approve')).click();
    await expect(page.locator(t('ade-review-submit-head'))).toBeVisible();
  },
);

// Contract git-review-refresh, backend half: reviewflow TestCommentRefresh.
reviewTest(
  'contract: a ref change shows a refresh indicator on the comment list, then the new anchors',
  async ({ relaunch }) => {
    type Listed = { at: string; comments: { range: { start: number }; path: string }[] };
    const sha = 'a'.repeat(40);
    const fixed = (l: Listed): Listed => ({ ...l, at: sha });
    const before = fixed(contract<Listed>('git-review-refresh', 'git:review.comment.list#before'));
    const after = fixed(
      contract<Listed>('git-review-refresh', 'git:review.comment.list#afterRefs'),
    );
    const page = await openReview(relaunch, [], {
      'review.comment.list': {
        __delayMs: 1500,
        __afterCall: { method: 'repo.changed', before, after },
      },
    });
    await page.locator(t('review-pane-comments')).click();
    const count = page.locator(t('review-comments-count'));
    await expect(count).toHaveText('1 comment', { timeout: 15_000 });
    const rows = page.locator(t('ade-review-window')).getByText(/^L\d+$/);
    await expect(rows).toHaveText(`L${before.comments[0]?.range.start}`);
    const refreshing = page.locator(t('review-comments-refreshing'));
    await expect(refreshing).toHaveCount(0);

    await gitStreamEmit(page, 'repo.changed', { repoId: target.gitRepoId, kind: 'refsChanged' });
    await expect(refreshing).toBeVisible();
    await expect(rows).toHaveText(`L${after.comments[0]?.range.start}`, { timeout: 15_000 });
    await expect(refreshing).toHaveCount(0);
  },
);

reviewTest('a ref change of the repo rechecks the head', async ({ relaunch }) => {
  const page = await openReview(relaunch, [], actionsGit());
  const checks = async () =>
    (await gitStreamRequests(page)).filter((r) => r === 'changeRequest.reviewState').length;
  await expect(page.locator(t('ade-review-head'))).toBeVisible();
  const before = await checks();
  await gitStreamEmit(page, 'repo.changed', { repoId: 'other-repo', kind: 'refsChanged' });
  await gitStreamEmit(page, 'repo.changed', { repoId: target.gitRepoId, kind: 'refsChanged' });
  await expect.poll(checks).toBeGreaterThan(before);
  expect(await checks()).toBe(before + 1);
});

reviewTest('no head indicator without a change request', async ({ relaunch }) => {
  const page = await openReview(relaunch, [], { 'changeRequest.reviewState': { kind: 'none' } });
  await expect(page.locator(t('ade-review-actions-trigger'))).toBeVisible();
  await expect(page.locator(t('ade-review-head'))).toHaveCount(0);
});

reviewTest('contract: a change request comment posts to the conversation', async ({ relaunch }) => {
  const page = await openReview(relaunch, [], actionsGit());
  await page.locator(t('ade-review-cr-comment')).click();
  await page.locator(t('ade-review-submit-body')).fill('@alice thanks');
  await page.locator(t('ade-review-submit')).click();
  await expect(page.locator(t('ade-review-posted'))).toContainText('Comment posted');
  expect(await gitStreamParams(page, 'changeRequest.comment')).toEqual([
    { repoId: target.gitRepoId, number: 7, body: '@alice thanks' },
  ]);
});

const LINE_ARGS = contract<Record<string, unknown>>(ACTIONS, 'args:changeRequest.lineComment');

async function openHostCompose(
  relaunch: Parameters<Parameters<typeof reviewTest>[2]>[0]['relaunch'],
  extraResults: Record<string, unknown>,
  hostReady = true,
) {
  const { page, modified } = await openHunkDiff(relaunch, { comments: [], extraResults });
  await expect(renderedLine(modified, 'CHANGED 100')).toHaveCount(1, { timeout: 15_000 });
  if (hostReady) await expect(page.locator(t('ade-review-head'))).toBeVisible();
  else {
    await expect
      .poll(async () => (await gitStreamRequests(page)).includes('changeRequest.reviewState'))
      .toBe(true);
  }
  return { page, thread: await openComposeFromGutter(page, modified) };
}

// Contract ade-review-actions, backend half: githostflow TestChangeRequestReviewActions.
reviewTest('contract: a PR comment posts on its line', async ({ relaunch }) => {
  const { page, thread } = await openHostCompose(relaunch, {
    ...actionsGit(),
    'changeRequest.lineComment': contract(ACTIONS, 'git:changeRequest.lineComment'),
  });
  await thread.getByTestId('review-thread-kind-host').click();
  await expect(thread.getByTestId('review-thread-host-hint')).toHaveText(
    'Posts to MR #7. Kira keeps no copy.',
  );
  await thread.getByTestId('review-thread-input').fill('tighten this');
  await thread.getByTestId('review-thread-send').click();
  await expect(thread.getByTestId('review-thread-posted')).toHaveText('Posted to MR #7');
  const posts = await gitStreamParams(page, 'changeRequest.lineComment');
  expect(posts).toHaveLength(1);
  expect(Object.keys(LINE_ARGS).sort()).toEqual(Object.keys(posts[0] as object).sort());
  expect(posts[0]).toEqual({
    repoId: target.gitRepoId,
    number: 7,
    path: 'src/pending.ts',
    range: { start: 100, end: 100 },
    headSha: actionsHead,
    body: 'tighten this',
  });
  expect(await gitStreamParams(page, 'review.comment.add')).toHaveLength(0);
});

reviewTest('contract: a moved PR head refuses the post', async ({ relaunch }) => {
  const { thread } = await openHostCompose(relaunch, {
    ...actionsGit(),
    'changeRequest.lineComment': contract(ACTIONS, 'git:changeRequest.lineComment#headMoved'),
  });
  await thread.getByTestId('review-thread-kind-host').click();
  await thread.getByTestId('review-thread-input').fill('tighten this');
  await thread.getByTestId('review-thread-send').click();
  await expect(thread.getByTestId('review-thread-error')).toContainText(
    'The MR head is not the commit shown here',
  );
  await expect(thread.getByTestId('review-thread-posted')).toHaveCount(0);
});

reviewTest('a stale head blocks the PR comment before any post', async ({ relaunch }) => {
  const { page, thread } = await openHostCompose(relaunch, actionsGit(false, '#stale'));
  await thread.getByTestId('review-thread-kind-host').click();
  await thread.getByTestId('review-thread-input').fill('tighten this');
  await expect(thread.getByTestId('review-thread-host-hint')).toContainText(
    'The MR head is not the commit shown here',
  );
  await expect(thread.getByTestId('review-thread-send')).toBeDisabled();
  expect(await gitStreamParams(page, 'changeRequest.lineComment')).toHaveLength(0);
});

reviewTest('no change request hides the PR comment tab', async ({ relaunch }) => {
  const { thread } = await openHostCompose(
    relaunch,
    { 'changeRequest.reviewState': { kind: 'none' } },
    false,
  );
  await expect(thread.getByTestId('review-thread-kind-question')).toBeVisible();
  await expect(thread.getByTestId('review-thread-kind-host')).toHaveCount(0);
});

reviewTest(
  'contract: your own change request disables approve and request changes',
  async ({ relaunch }) => {
    const page = await openReview(relaunch, [], actionsGit(true));
    await page.locator(t('ade-review-actions-trigger')).click();
    for (const event of ['approve', 'requestChanges']) {
      await expect(page.locator(t(`ade-review-action-${event}`))).toHaveAttribute(
        'data-disabled',
        '',
      );
      await expect(page.locator(t(`ade-review-action-${event}-reason`))).toContainText(
        'your own MR',
      );
    }
    await expect(page.locator(t('ade-review-action-comment'))).not.toHaveAttribute(
      'data-disabled',
      '',
    );
  },
);

reviewTest('contract: a refused review shows the host reason', async ({ relaunch }) => {
  const page = await openReview(relaunch, [], actionsGit(true));
  await page.locator(t('ade-review-actions-trigger')).click();
  await page.locator(t('ade-review-action-comment')).click();
  await page.locator(t('ade-review-submit-body')).fill('please look');
  await page.locator(t('ade-review-submit')).click();
  await expect(page.locator(t('ade-review-submit-error'))).toContainText(
    'you cannot approve your own merge request',
  );
  await expect(page.getByRole('dialog')).toBeVisible();
});

const FOREIGN = 'ade-review-foreign';
const foreignTarget = (key: string) => {
  const { branch, changeRequest } = contract(
    FOREIGN,
    `AdeTaskService.ReviewWindowTarget#${key}`,
  ) as { branch: string; changeRequest: number };
  return { ...target, branch, changeRequest };
};
const foreignHead = (contract(FOREIGN, 'git:changeRequest.reviewState#fork') as { headSha: string })
  .headSha;

reviewTest(
  "contract: another person's change request can be approved and commented on",
  async ({ relaunch }) => {
    const page = await openReview(
      relaunch,
      [{ channel: IPC.adeTaskReviewWindowTarget, response: foreignTarget('fork') }],
      {
        'changeRequest.reviewState': contract(FOREIGN, 'git:changeRequest.reviewState#fork'),
        'changeRequest.submitReview': contract(FOREIGN, 'git:changeRequest.submitReview#fork'),
        'changeRequest.comment': contract(FOREIGN, 'git:changeRequest.comment#fork'),
      },
    );
    await page.locator(t('ade-review-actions-trigger')).click();
    for (const event of ['approve', 'requestChanges', 'comment']) {
      await expect(page.locator(t(`ade-review-action-${event}`))).not.toHaveAttribute(
        'data-disabled',
        '',
      );
      await expect(page.locator(t(`ade-review-action-${event}-reason`))).toHaveCount(0);
    }
    await page.locator(t('ade-review-action-approve')).click();
    await page.locator(t('ade-review-submit')).click();
    await expect(page.locator(t('ade-review-posted'))).toContainText('Review submitted');
    expect((await gitStreamParams(page, 'changeRequest.reviewState'))[0]).toEqual({
      repoId: target.gitRepoId,
      branch: 'forker/main',
      number: 12,
    });
    expect(await gitStreamParams(page, 'changeRequest.submitReview')).toEqual([
      { repoId: target.gitRepoId, number: 12, event: 'approve', body: '', headSha: foreignHead },
    ]);
    await page.locator(t('ade-review-cr-comment')).click();
    await page.locator(t('ade-review-submit-body')).fill('Looks good, one nit');
    await page.locator(t('ade-review-submit')).click();
    await expect(page.locator(t('ade-review-posted'))).toContainText('Comment posted');
    expect(await gitStreamParams(page, 'changeRequest.comment')).toEqual([
      { repoId: target.gitRepoId, number: 12, body: 'Looks good, one nit' },
    ]);
  },
);

reviewTest(
  'contract: a remote-only branch finds its change request by head name',
  async ({ relaunch }) => {
    const page = await openReview(
      relaunch,
      [{ channel: IPC.adeTaskReviewWindowTarget, response: foreignTarget('remote') }],
      { 'changeRequest.reviewState': contract(FOREIGN, 'git:changeRequest.reviewState#remote') },
    );
    await page.locator(t('ade-review-actions-trigger')).click();
    await expect(page.locator(t('ade-review-action-approve'))).not.toHaveAttribute(
      'data-disabled',
      '',
    );
    const [params] = await gitStreamParams(page, 'changeRequest.reviewState');
    expect(params).toEqual({ repoId: target.gitRepoId, branch: 'origin/feat/x' });
  },
);

reviewTest('a branch with no change request shows why Review is off', async ({ relaunch }) => {
  const page = await openReview(relaunch, [], { 'changeRequest.reviewState': { kind: 'none' } });
  const trigger = page.locator(t('ade-review-actions-trigger'));
  await expect(trigger).toBeDisabled();
  await trigger.hover({ force: true });
  await expect(page.locator('[data-slot="tooltip-content"]')).toContainText(
    'No CR found for this branch.',
  );
});

const openCommentDialog = async (
  relaunch: Parameters<Parameters<typeof reviewTest>[2]>[0]['relaunch'],
  viewport?: { width: number; height: number },
): Promise<UiPage> => {
  const page = await openReview(relaunch, [], actionsGit());
  if (viewport) await page.setViewportSize(viewport);
  await page.locator(t('ade-review-cr-comment')).click();
  await expect(page.getByRole('dialog')).toBeVisible();
  return page;
};

reviewTest('the review dialog fits a small window', async ({ relaunch }) => {
  const viewport = { width: 560, height: 420 };
  const page = await openCommentDialog(relaunch, viewport);
  const d = await boxOf(page.getByRole('dialog'));
  expect(d.x).toBeGreaterThanOrEqual(0);
  expect(d.y).toBeGreaterThanOrEqual(0);
  expect(d.x + d.width).toBeLessThanOrEqual(viewport.width);
  expect(d.y + d.height).toBeLessThanOrEqual(viewport.height);
  await expect(page.locator(t('ade-review-submit'))).toBeInViewport();
  await expect(page.locator(t('ade-review-submit-body'))).toBeInViewport();
  expect((await boxOf(page.locator(t('ade-review-submit-body')))).height).toBeGreaterThanOrEqual(
    96,
  );
});

reviewTest('the review dialog resizes from its edges', async ({ relaunch }) => {
  const page = await openCommentDialog(relaunch);
  const dialog = page.getByRole('dialog');
  const body = page.locator(t('ade-review-submit-body'));
  const drag = async (id: string, dx: number, dy: number) => {
    const h = await boxOf(page.locator(t(id)));
    const x = h.x + h.width / 2;
    const y = h.y + h.height / 2;
    await page.mouse.move(x, y);
    await page.mouse.down();
    await page.mouse.move(x + dx, y + dy, { steps: 8 });
    await page.mouse.up();
  };
  const d0 = await boxOf(dialog);
  const t0 = await boxOf(body);
  const handleX = page.locator(t('dialog-resize-x'));
  await expect(handleX).toHaveAttribute('aria-valuenow', String(Math.round(d0.width)));
  await expect(handleX).toHaveAttribute('aria-valuemin', '320');

  const hb = await boxOf(handleX);
  await page.mouse.move(hb.x + hb.width / 2, hb.y + hb.height / 2);
  await page.mouse.down();
  await page.mouse.move(hb.x + hb.width / 2 + 80, hb.y + hb.height / 2, { steps: 6 });
  await expect.poll(async () => (await boxOf(dialog)).width).toBeGreaterThan(d0.width + 100);
  await windowEvent(page, 'blur');
  await expect.poll(async () => (await boxOf(dialog)).width).toBeCloseTo(d0.width, -1);
  await page.mouse.up();

  await drag('dialog-resize-x', 100, 0);
  await expect.poll(async () => (await boxOf(dialog)).width).toBeGreaterThan(d0.width + 196);
  const d1 = await boxOf(dialog);
  expect(Math.abs(d1.x + d1.width - (d0.x + d0.width) - 100)).toBeLessThanOrEqual(2);
  expect(Math.abs(d1.width - d0.width - 200)).toBeLessThanOrEqual(4);

  await drag('dialog-resize-y', 0, 80);
  await expect.poll(async () => (await boxOf(body)).height).toBeGreaterThanOrEqual(t0.height + 150);

  const viewportWidth = page.viewportSize()?.width ?? 0;
  await drag('dialog-resize-x', 2000, 0);
  await expect
    .poll(async () => (await boxOf(dialog)).width)
    .toBeGreaterThan(viewportWidth * 0.9 - 2);
  const wide = (await boxOf(dialog)).width;
  expect(wide).toBeLessThanOrEqual(viewportWidth * 0.9 + 1);

  await page.locator(t('dialog-resize-x')).focus();
  await page.keyboard.press('ArrowLeft');
  await expect.poll(async () => (await boxOf(dialog)).width).toBeLessThan(wide);

  await page.keyboard.press('Escape');
  await expect(dialog).toHaveCount(0);
  await page.locator(t('ade-review-cr-comment')).click();
  await expect(dialog).toBeVisible();
  await expect.poll(async () => (await boxOf(dialog)).width).toBeCloseTo(d0.width, -1);
});

const longComment = (extra: object = {}) => ({
  ...HUNK_COMMENT,
  range: { start: 100, end: 100 },
  body: Array.from({ length: 80 }, (_, i) => `body line ${i + 1}`).join('\n'),
  ...extra,
});

const ADDED = {
  comment: { ...HUNK_COMMENT, id: '2', range: { start: 100, end: 100 }, body: 'x' },
};

async function openComposeFromGutter(page: UiPage, modified: UiLocator) {
  await renderedLine(modified, 'CHANGED 100').hover();
  await modified.locator(part('review-line-number-added')).click();
  const thread = page.locator(t('review-thread'));
  await expect(thread).toBeVisible();
  return thread;
}

reviewTest('a long thread stays inside the editor and scrolls by wheel', async ({ relaunch }) => {
  const { page, modified } = await openHunkDiff(relaunch, {
    comments: [longComment()],
    line101: `LONGLINE ${'x'.repeat(400)}`,
  });
  await expect(renderedLine(modified, 'CHANGED 100')).toHaveCount(1, { timeout: 15_000 });
  await modified.locator(part('review-line-number-comment')).click();
  const thread = page.locator(t('review-thread'));
  await expect(thread).toBeVisible();

  const editor = await boxOf(modified);
  const box = await boxOf(thread);
  expect(box.x + box.width).toBeLessThanOrEqual(editor.x + editor.width + 1);
  expect(box.y + box.height).toBeLessThanOrEqual(editor.y + editor.height + 1);
  expect(box.height).toBeLessThanOrEqual(editor.height * 0.8 + 1);
  const probe = renderedLine(modified, 'line 99');
  const probeBefore = (await boxOf(probe)).y;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await expect
    .poll(async () => {
      await page.mouse.wheel(0, 300);
      return scroll(thread)
        .read()
        .then((s) => s.top);
    })
    .toBeGreaterThan(0);
  expect((await boxOf(probe)).y).toBe(probeBefore);
  await thread.getByTestId('review-thread-state').scrollIntoViewIfNeeded();
  await expect(thread.getByTestId('review-thread-state')).toBeVisible();
});

reviewTest(
  'the compose form grows to a cap, then scrolls, and never overlaps',
  async ({ relaunch }) => {
    const { page, modified } = await openHunkDiff(relaunch, { comments: [] });
    await expect(renderedLine(modified, 'CHANGED 100')).toHaveCount(1, { timeout: 15_000 });
    const thread = await openComposeFromGutter(page, modified);
    const input = thread.getByTestId('review-thread-input');
    const below = renderedLine(modified, 'line 101');
    const editor = await boxOf(modified);

    const small = await boxOf(thread);
    await input.fill(Array.from({ length: 40 }, (_, i) => `row ${i + 1}`).join('\n'));
    await expect.poll(async () => (await boxOf(thread)).height).toBeGreaterThan(small.height);
    const grown = await boxOf(thread);
    expect(grown.height).toBeLessThanOrEqual(editor.height * 0.8 + 1);
    expect(grown.y + grown.height).toBeLessThanOrEqual((await boxOf(below)).y + 1);
    await expect
      .poll(async () => {
        const { height, clientHeight } = await scroll(thread).read();
        return height > clientHeight;
      })
      .toBe(true);
  },
);

reviewTest('compose opens on Question', async ({ relaunch }) => {
  const { page, modified } = await openHunkDiff(relaunch, { comments: [] });
  await expect(renderedLine(modified, 'CHANGED 100')).toHaveCount(1, { timeout: 15_000 });
  const thread = await openComposeFromGutter(page, modified);
  const kinds = thread
    .getByTestId('review-thread-kind')
    .locator('[data-testid^="review-thread-kind-"]');
  await expect(kinds.first()).toHaveAttribute('data-testid', 'review-thread-kind-question');
  await expect(kinds.first()).toHaveAttribute('aria-pressed', 'true');
});

reviewTest('keystrokes in the composer stay in the composer', async ({ relaunch }) => {
  const { page, modified } = await openHunkDiff(relaunch, {
    comments: [],
    extraResults: { 'review.comment.add': ADDED },
  });
  await expect(renderedLine(modified, 'CHANGED 100')).toHaveCount(1, { timeout: 15_000 });
  const thread = await openComposeFromGutter(page, modified);
  const input = thread.getByTestId('review-thread-input');
  await expect(input).toBeFocused();

  await input.click();
  const kb = page.keyboard;
  await kb.type('abc');
  await kb.press('ArrowLeft');
  await kb.press('Backspace');
  await kb.press('Enter');
  await kb.type('d');
  await kb.press('Home');
  await kb.type('x');
  await expect(input).toHaveValue('a\nxdc');
  await kb.press('ControlOrMeta+A');
  await kb.type('z');
  await expect(input).toHaveValue('z');

  await kb.press('Escape');
  await expect(thread).toHaveCount(0);

  await openComposeFromGutter(page, modified);
  await input.fill('typed');
  await kb.press('Meta+Enter');
  await expect
    .poll(async () => (await gitStreamRequests(page)).includes('review.comment.add'))
    .toBe(true);
  expect((await gitStreamParams(page, 'review.comment.add'))[0]).toMatchObject({
    path: 'src/pending.ts',
    range: { start: 100, end: 100 },
    body: 'typed',
    kind: 'question',
  });
});

// Contract git-review-edit, backend half: reviewflow TestCommentEdit.
reviewTest(
  'contract: editing a review comment sends the edit and shows the stored body',
  async ({ relaunch }) => {
    type Listed = { at: string; comments: { body: string; kind: string }[] };
    const before = contract<Listed>('git-review-edit', 'git:review.comment.list#before');
    const edited = contract<Listed>('git-review-edit', 'git:review.comment.list#edited');
    const onLine = (c: object) => ({
      ...c,
      path: 'src/pending.ts',
      range: { start: 100, end: 100 },
    });
    const { page, modified } = await openHunkDiff(relaunch, {
      comments: [],
      extraResults: {
        'review.comment.list': {
          __afterCall: {
            method: 'review.comment.edit',
            before: { ...before, at: 'a'.repeat(40), comments: before.comments.map(onLine) },
            after: { ...edited, at: 'a'.repeat(40), comments: edited.comments.map(onLine) },
          },
        },
        'review.comment.edit': contract('git-review-edit', 'git:review.comment.edit#ok'),
      },
    });
    await expect(renderedLine(modified, 'CHANGED 100')).toHaveCount(1, { timeout: 15_000 });
    await modified.locator(part('review-line-number-comment')).click();
    const thread = page.locator(t('review-thread'));
    await expect(thread.getByTestId('review-thread-body')).toHaveText(
      before.comments[0]?.body ?? '',
    );
    await thread.getByTestId('review-thread-edit').click();
    await thread.getByTestId('review-thread-kind-question').click();
    await thread.getByTestId('review-thread-input').fill(edited.comments[0]?.body ?? '');
    await thread.getByTestId('review-thread-save').click();
    await expect
      .poll(async () => (await gitStreamParams(page, 'review.comment.edit'))[0])
      .toMatchObject({ body: edited.comments[0]?.body, kind: 'question' });
    await expect(thread.getByTestId('review-thread-body')).toHaveText(
      edited.comments[0]?.body ?? '',
    );
  },
);

reviewTest(
  'the context menu adds a review comment from the keyboard route',
  async ({ relaunch }) => {
    const { page, modified } = await openHunkDiff(relaunch, { comments: [] });
    await expect(renderedLine(modified, 'CHANGED 100')).toHaveCount(1, { timeout: 15_000 });
    await expect(page.locator(t('repo-diff-editor'))).toHaveAttribute('data-review-ready', 'true');
    await renderedLine(modified, 'CHANGED 100').click({ button: 'right' });
    const addItem = page.getByRole('menuitem', { name: 'Add review comment' });
    await addItem.hover();
    await addItem.click();
    const thread = page.locator(t('review-thread'));
    await expect(thread).toBeVisible();
    await thread.getByTestId('review-thread-input').fill('from the menu');
    await thread.getByTestId('review-thread-send').click();
    await expect
      .poll(async () => (await gitStreamParams(page, 'review.comment.add'))[0])
      .toMatchObject({ range: { start: 100, end: 100 }, body: 'from the menu' });
  },
);

reviewTest(
  'a 3000-file review list renders a window and steps to a far row',
  async ({ relaunch }) => {
    const paths = Array.from(
      { length: 3000 },
      (_, i) => `src/file-${String(i).padStart(4, '0')}.ts`,
    );
    const REVIEWED = 2500;
    const page = await openDiffWindow(relaunch, paths, {
      'review.files': {
        ...REVIEW_FILES,
        files: paths.map((path, i) => ({
          change: change(path),
          review: status(i < REVIEWED ? 'full' : 'none', false),
        })),
      },
      'file.read': { kind: 'found', content: 'x\n' },
    });
    const tree = page.locator(t('review-files-tree'));
    const rows = tree.locator(t('file-tree-row'));
    await expect(rows.first()).toBeVisible();
    expect(await rows.count()).toBeLessThan(100);

    await page.locator(t('review-next-unreviewed')).click();
    const far = rows.filter({ hasText: paths[REVIEWED].split('/')[1] });
    await expect(far).toHaveAttribute('aria-selected', 'true');
    const [rowBox, treeBox] = await Promise.all([boxOf(far), boxOf(tree)]);
    expect(rowBox.y).toBeGreaterThanOrEqual(treeBox.y);
    expect(rowBox.y + rowBox.height).toBeLessThanOrEqual(treeBox.y + treeBox.height + 1);
    expect(await rows.count()).toBeLessThan(100);
  },
);
