import { expect, reviewTest, test } from './fixtures';
import { adeBoard, openPlan, revealRow, selectTask } from './support/adeV2';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';
import { emitWailsEvent } from './support/mockRuntime';
import { GIT, reviewControl, t, target, webAppRepoControl } from './support/reviewHunkDiff';
import { OPEN } from './support/reviewWindow';
import type { ControlSnapshot } from './support/types';

// Review code on a branch with only uncommitted changes. Backend half: adeflow
// TestReviewUncommittedOnly.

const SCENARIO = 'ade-review-uncommitted';
const tip = '[data-slot="tooltip-content"]';
const row = (id: string) => `[data-testid="ade-branch-row"][data-branch-id="${id}"]`;

type Facts = { name: string; ahead: number; base: string; dirty: unknown[] };
// Only the backend's own facts: the rest of the fixture branch (its ids) stays.
const boardWith = (facts: Pick<Facts, 'ahead' | 'dirty'> & Partial<Facts>): ControlSnapshot => ({
  channel: IPC.adeTaskBoard,
  response: adeBoard((b) => {
    const br = b.branches.find((x) => x.id === 'b_deps');
    if (!br) throw new Error('fixture branch missing');
    const { name, ahead, base, dirty } = facts;
    Object.assign(br, { ...(name ? { name, base } : {}), ahead, dirty });
  }),
});
const openCalls = (control: { log(): { channel: string; args?: unknown }[] }) =>
  control.log().filter((e) => e.channel === IPC.adeTaskOpenReviewWindow);

test('Review code opens a branch with only uncommitted changes', async ({ relaunch }) => {
  const facts = contract<Facts>(SCENARIO, 'AdeTaskService.Branch#uncommittedOnly');
  const { window: page, control } = await openPlan(relaunch, [OPEN, boardWith(facts)]);
  const btn = page.locator(`${row('b_deps')} ${t('ade-branch-review')}`);
  await revealRow(page, 'b_deps', 'board', 'ade-branch-review');
  await expect(btn).toBeEnabled();
  await btn.hover({ force: true });
  const tooltip = page.locator(tip);
  await expect(tooltip).toContainText('uncommitted change');
  await expect(tooltip).toContainText('no commits yet');
  await expect(tooltip.locator('[data-var="branch"]')).toHaveText(facts.name);
  await page.mouse.move(0, 0);

  await selectTask(page, 'T_deps');
  await expect(page.locator(t('ade-panel-review'))).toBeEnabled();
  await revealRow(page, 'b_deps', 'board', 'ade-branch-review');
  await btn.click();
  await expect.poll(() => openCalls(control)).toHaveLength(1);
  // The contract's args carry the backend's id; the fixture branch keeps its own.
  const sent = openCalls(control)[0]?.args as object;
  expect(Object.keys(sent).sort()).toEqual(
    Object.keys(contract<object>(SCENARIO, 'args:AdeTaskService.OpenReviewWindow')).sort(),
  );
  expect(sent).toMatchObject({ branchId: 'b_deps', agent: null });
});

test('a mixed branch says it adds uncommitted changes', async ({ relaunch }) => {
  const facts = contract<Facts>(SCENARIO, 'AdeTaskService.Branch#mixed');
  const { window: page } = await openPlan(relaunch, [OPEN, boardWith(facts)]);
  const btn = page.locator(`${row('b_deps')} ${t('ade-branch-review')}`);
  await revealRow(page, 'b_deps', 'board', 'ade-branch-review');
  await expect(btn).toBeEnabled();
  await btn.hover({ force: true });
  await expect(page.locator(tip)).toContainText('plus 1 uncommitted change');
});

test('a branch with nothing to review stays disabled', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, [
    OPEN,
    boardWith({ ahead: 0, dirty: [] }),
  ]);
  const btn = page.locator(`${row('b_deps')} ${t('ade-branch-review')}`);
  await revealRow(page, 'b_deps', 'board', 'ade-branch-review');
  await expect(btn).toBeDisabled();
  await btn.hover({ force: true });
  await expect(page.locator(tip)).toContainText('no uncommitted changes');
  // The menu command takes the selected task: it must be the one under test.
  await selectTask(page, 'T_deps');
  await emitWailsEvent(page, IPC.reviewCode, null);
  await expect(btn).toBeDisabled();
  expect(openCalls(control)).toHaveLength(0);
});

const working = contract<{ files: { path: string }[]; contentHashes: Record<string, string> }>(
  SCENARIO,
  'AdeTaskService.ReviewWorking#uncommittedOnly',
);
// The contract masks the base, so the fixture names it.
const emptyRange = {
  ...contract<object>(SCENARIO, 'git:review.resolveBase#uncommittedOnly'),
  base: 'main',
};
const git = (range: object) => ({
  ...GIT,
  extraResults: { ...GIT.extraResults, 'review.resolveBase': range },
});
const sideText = { kind: 'found', text: 'x\n', bytes: 2, limitBytes: 8_388_608 };
const diff = {
  path: working.files[0]?.path ?? '',
  language: 'plaintext',
  head: sideText,
  worktree: { ...sideText, text: 'y\n' },
  contentHash: working.contentHashes[working.files[0]?.path ?? ''],
};
const REPOS: ControlSnapshot[] = [...webAppRepoControl()];
const control = (files: object[]) =>
  reviewControl([
    ...REPOS,
    {
      channel: IPC.adeTaskReviewWorking,
      response: { ...working, files, worktree: target.worktree },
    },
    { channel: IPC.adeTaskReviewWorkingComments, response: { comments: [] } },
    { channel: IPC.adeTaskReviewWorkingDiff, response: diff },
    // The diff's review layer reads the file's hunks.
    {
      channel: IPC.adeTaskReviewWorkingFile,
      response: {
        path: diff.path,
        body: { kind: 'text', hunks: [] },
        reviewedRanges: [],
        lineCount: 0,
        contentKind: 'text',
      },
    },
  ]);

reviewTest('the review window shows uncommitted work with no commits', async ({ relaunch }) => {
  const { window: page, control: mock } = await relaunch({
    control: control(working.files),
    gitStream: git(emptyRange),
  });
  await page.locator(t('ade-review-window')).waitFor();
  const section = page.locator(t('review-working'));
  await expect(section).toBeVisible();
  const path = working.files[0]?.path ?? '';
  await expect(section.locator(t('file-tree-row'))).toContainText(path.split('/').pop() ?? path);
  await expect(page.locator(t('review-empty'))).toContainText('adds no commits to “main”');
  await expect(page.locator(t('review-pane-files'))).toBeVisible();
  await expect(page.locator(t('review-pane-comments'))).toBeVisible();
  await expect(page.locator(t('review-pane-commits'))).toHaveCount(0);
  await expect(page.locator(t('review-committed-header'))).toHaveCount(0);

  await section.locator(t('file-tree-row')).first().click();
  await expect(page.locator(t('repo-diff-uncommitted'))).toHaveText('Uncommitted');
  expect(calls(mock, IPC.adeTaskReviewWorking).length).toBeGreaterThan(0);
});

reviewTest('no commits and a clean worktree keep the empty text', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: control([]), gitStream: git(emptyRange) });
  await page.locator(t('ade-review-window')).waitFor();
  await expect(page.locator(t('review-empty'))).toBeVisible();
  await expect(page.locator(t('review-toolbar'))).toHaveCount(0);
  await expect(page.locator(t('review-working'))).toHaveCount(0);
});
