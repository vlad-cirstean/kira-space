import { dragTab } from '@workbench/testing/ui/drag';
import { otherDriver } from '@workbench/testing/ui/driver/web';
import { center } from '@workbench/testing/ui/panelResize';
import { defaultSettings } from '../support/appConstants';
import { expect, part, type Relaunch, settle, style, test, type UiPage } from './fixtures';
import { contract } from './support/contract';
import {
  gitStreamParams,
  gitStreamRequests,
  installGitStreamMock,
  openedRepo,
  repoOpenOk,
} from './support/gitStreamMock';
import {
  buildGraphStreamChunk,
  buildMultiBranchChunk,
  buildMultiBranchRefsList,
  buildOneCommitChunk,
  MULTI_BRANCH_FEATURE_NEWER_HIDDEN_COUNT,
  MULTI_BRANCH_FEATURE_NEWER_NAME,
} from './support/graphStreamFixture';
import { IPC } from './support/ipcChannels';
import { emitWailsEvent } from './support/mockRuntime';
import { restoredRepoTabs } from './support/repoFiles';
import { repoRowById, repoTab } from './support/repoRows';
import { webStyle } from './support/twoDrivers';
import type { ControlSnapshot } from './support/types';

// Proves what a unit test cannot reach: a repo workspace's pinned-plus-preview tab strip, and that
// Studio's never shows a repo tab.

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

/** Cursor to line 2 whatever line the click landed on (files have at most 3 lines). */
async function cursorToLine2(page: UiPage): Promise<void> {
  for (let i = 0; i < 4; i++) await page.keyboard.press('ArrowUp');
  await page.keyboard.press('ArrowDown');
}

const DIFF_SNAP: ControlSnapshot = {
  channel: IPC.codeWorkspaceReadDiff,
  args: { id: REPO.id, path: 'c.ts' },
  response: {
    path: 'c.ts',
    language: 'typescript',
    head: { kind: 'found', text: 'export const c = 1;\n', bytes: 20, limitBytes: 8 * 1024 * 1024 },
    worktree: {
      kind: 'found',
      text: 'export const c = 2;\n',
      bytes: 20,
      limitBytes: 8 * 1024 * 1024,
    },
  },
};

function readFileSnap(path: string, text: string): ControlSnapshot {
  return {
    channel: IPC.codeWorkspaceReadFile,
    args: { id: REPO.id, path },
    response: {
      kind: 'found',
      text,
      bytes: text.length,
      limitBytes: 8 * 1024 * 1024,
      language: 'typescript',
    },
  };
}

const CONTROL: ControlSnapshot[] = [
  { channel: IPC.codeWorkspaceListRepos, response: [REPO] },
  readFileSnap('a.ts', 'export const a = 1;\n'),
  readFileSnap('b.ts', 'export const b = 2;\n'),
];

const WORKTREE_PATH = '/tmp/demo-repo-feature';
const WORKTREE_REPO = {
  id: 'repo-2',
  name: 'demo-repo-feature',
  root: WORKTREE_PATH,
  repoId: WORKTREE_PATH,
  sortOrder: 2,
  color: 'none',
  createdAt: '2026-01-02T00:00:00.000Z',
  hidden: false,
};
const WORKTREE_LIST_RESULT = {
  worktrees: contract<{ worktrees: Record<string, unknown>[] }>(
    'git-worktree',
    'git:worktree.list#after-add',
  ).worktrees.map((w, i) => ({
    ...w,
    path: i === 0 ? REPO.repoId : WORKTREE_PATH,
    head: String(i).repeat(40),
  })),
};

test('a repo workspace: the pinned graph tab is alone and unclosable', async ({ relaunch }) => {
  const { window: page } = await relaunch({ gitStream: { repoId: REPO.repoId }, control: CONTROL });

  await expect(repoRowById(page, REPO.id)).toBeVisible();

  // One click, not a double click: the first auto-switches to Files, so a second lands on the Files
  // view-strip.
  await repoRowById(page, REPO.id).click();
  await page.locator('[data-testid="git-panel-tab-repos"]').click();
  await expect(repoRowById(page, REPO.id)).toHaveAttribute('aria-selected', 'true');

  await expect(repoTab(page)).toHaveCount(1);
  const graphTab = repoTab(page, 'repo-graph');
  await expect(graphTab).toHaveCount(1);
  await expect(graphTab.locator('[data-testid="tab-close"]')).toHaveCount(0);
});

test('a repo workspace: a working-tree diff tab renders the diff host', async ({ relaunch }) => {
  const { window: page } = await relaunch({
    gitStream: { repoId: REPO.repoId },
    control: [
      { channel: IPC.codeWorkspaceListRepos, response: [REPO] },
      DIFF_SNAP,
      restoredRepoTabs(REPO.id, [{ kind: 'repo-diff', path: 'c.ts', active: true }]),
    ],
  });

  await expect(repoTab(page)).toHaveCount(2);
  const diffTab = repoTab(page, 'repo-diff');
  await expect(diffTab).toHaveCount(1);
  await expect(diffTab).toHaveAttribute('data-preview', 'false');
  await expect(diffTab).toContainText('c.ts (Working Tree)');
  await expect(page.locator('[data-testid="repo-diff-editor"]')).toBeVisible();
});

test('a repo workspace: switching the panel to Review mounts the review sidebar', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: CONTROL });
  await installGitStreamMock(page, REPO.repoId, { 'repo.open': repoOpenOk(REPO) });

  await repoRowById(page, REPO.id).click();
  await page.locator('[data-testid="git-panel-tab-review"]').click();

  await expect(page.locator('[data-testid="repo-review-host"]')).toBeVisible();
  const picker = page.locator('[data-testid="review-no-branch"]');
  await expect(picker).toBeVisible();
  await expect(picker.getByText('main', { exact: true })).toBeVisible();
});

test('a repo workspace: the panel has two top-level tabs (Repos/Review), no Files tab', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: CONTROL });
  await installGitStreamMock(page, REPO.repoId);

  await repoRowById(page, REPO.id).click();

  const topTabs = page.locator(
    '[data-testid="git-panel-tab-repos"], [data-testid="git-panel-tab-review"]',
  );
  await expect(topTabs).toHaveCount(2);
  const labels = await topTabs.allTextContents();
  expect(labels.map((l) => l.trim())).toEqual(['Repositories', 'Review']);

  await page.locator('[data-testid="git-panel-tab-review"]').click();
  await expect(page.locator('[data-testid="repo-review-host"]')).toBeVisible();
});

test('a repo workspace: the blame annotation stays off with no git record, and its setting toggles safely', async ({
  relaunch,
}) => {
  // repoId '' (a plain-folder import) reads as falsy to `gitRepoIdFor`, which blameAnnotation.ts
  // checks.
  const NO_GIT_REPO = { ...REPO, id: 'repo-no-git', repoId: '' };
  const { window: page } = await relaunch({
    gitStream: { repoId: REPO.repoId },
    control: [
      { channel: IPC.codeWorkspaceListRepos, response: [NO_GIT_REPO] },
      restoredRepoTabs(NO_GIT_REPO.id, [{ kind: 'repo-file', path: 'a.ts', active: true }]),
      {
        channel: IPC.codeWorkspaceReadFile,
        args: { id: NO_GIT_REPO.id, path: 'a.ts' },
        response: {
          kind: 'found',
          text: 'export const a = 1;\n',
          bytes: 21,
          limitBytes: 8 * 1024 * 1024,
          language: 'typescript',
        },
      },
      { channel: IPC.settingsSet, response: defaultSettings },
    ],
  });

  const editor = page.locator('[data-testid="repo-file-editor"]');
  await expect(editor).toBeVisible();
  await expect(page.locator(part('editor-blame'))).toHaveCount(0);

  await page.click('[data-testid="open-settings"]');
  await expect(page.locator('[data-testid="settings-dialog"]')).toBeVisible();
  await page.click('[data-testid="settings-inline-blame"]');
  await page.click('[data-testid="settings-inline-blame"]');
  await page.click('[data-testid="settings-save"]');
  await expect(page.locator('[data-testid="settings-dialog"]')).toHaveCount(0);

  await expect(editor).toBeVisible();
  await expect(page.locator(part('editor-blame'))).toHaveCount(0);
});

// Status-bar blame on a worktree tab and a revision-pinned tab; the pinned tab sends `rev`.
test('contract: a repo workspace: the inline blame follows the cursor, the main bar shows none, on a worktree tab and a revision-pinned tab (P76, P796)', async ({
  relaunch,
}) => {
  const BLAME_RESULT = {
    ...contract<{ author: string; summary: string }>('git-blame', 'git:blame.line#line-2'),
    sha: 'a'.repeat(40),
    authorTimeSeconds: 1_700_000_000,
  };

  {
    const { window: page } = await relaunch({
      control: [
        ...CONTROL,
        restoredRepoTabs(REPO.id, [{ kind: 'repo-file', path: 'a.ts', active: true }]),
      ],
      gitStream: {
        repoId: REPO.repoId,
        extraResults: { 'repo.open': repoOpenOk(REPO), 'blame.line': BLAME_RESULT },
      },
    });

    const editor = page.locator('[data-testid="repo-file-editor"]');
    await expect(editor).toBeVisible();
    const blameStatus = page.locator('[data-testid="blame-status"]');
    await expect(blameStatus).toHaveCount(0); // nothing resolved until the cursor actually moves

    await editor.locator(part('editor-lines')).click();
    await page.keyboard.press('ArrowDown');

    await expect(page.locator(part('editor-blame'))).toContainText(BLAME_RESULT.author);
    await expect(blameStatus).toHaveCount(0); // the main window's bar never shows blame
  }

  {
    // Revision-pinned repo-file tab, seeded restored and `active`.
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
              path: 'a.ts',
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
          'blame.line': BLAME_RESULT,
          'file.read': { kind: 'found', content: 'export const a = 1;\nexport const b = 2;\n' },
        },
      },
    });

    const editor = page.locator('[data-testid="repo-file-editor"]');
    await expect(editor.locator(part('editor-lines'))).toContainText('export const a = 1;');
    await editor.locator(part('editor-lines')).click();
    await cursorToLine2(page);

    const blameStatus = page.locator('[data-testid="blame-status"]');
    await expect(page.locator(part('editor-blame'))).toContainText(BLAME_RESULT.author);
    await expect(blameStatus).toHaveCount(0);
    await expect
      .poll(async () => await gitStreamParams(page, 'blame.line'))
      .toContainEqual({ repoId: REPO.repoId, path: 'a.ts', line: 2, rev: REV });
  }
});

// Inline blame in diff views, same scenario as the backend half (gitflow TestBlameLineAtRevision,
// contract git-blame): the modified pane blames the revision it shows.
const DIFF_BLAME = {
  ...contract<{ author: string; summary: string }>('git-blame', 'git:blame.line#rev-line-3'),
  sha: 'a'.repeat(40),
  authorTimeSeconds: 1_700_000_000,
};
const DIFF_LEFT = 'c'.repeat(40);
const DIFF_RIGHT = 'd'.repeat(40);
const SIDE_OLD = 'export const a = 1;\nexport const b = 2;\n';
const SIDE_NEW = 'export const a = 1;\nexport const b = 3;\nexport const c = 4;\n';

// file.read answers the left side first.
function blameDiffStream(sides: readonly unknown[]) {
  return {
    repoId: REPO.repoId,
    extraResults: {
      'repo.open': repoOpenOk(REPO),
      'blame.line': DIFF_BLAME,
      'file.read': { __sequence: sides },
    },
  };
}

const found = (content: string) => ({ kind: 'found', content });

test('contract: a repo workspace: a commit diff blames the modified side at its revision', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({
    control: [
      { channel: IPC.codeWorkspaceListRepos, response: [REPO] },
      restoredRepoTabs(REPO.id, [
        {
          kind: 'repo-diff',
          path: 'c.ts',
          active: true,
          state: { left: DIFF_LEFT, right: DIFF_RIGHT, leftLabel: 'old', rightLabel: 'new' },
        },
      ]),
    ],
    gitStream: blameDiffStream([found(SIDE_OLD), found(SIDE_NEW)]),
  });

  const modified = page.locator(
    `[data-testid="repo-diff-editor"] ${part('diff-modified')} ${part('editor-lines')}`,
  );
  await expect(modified).toContainText('export const c = 4;');
  await modified.click();
  await cursorToLine2(page);

  const inline = page.locator(part('editor-blame'));
  await expect(inline).toContainText(DIFF_BLAME.author);
  await expect(inline).toContainText(DIFF_BLAME.summary);
  await expect
    .poll(async () => await gitStreamParams(page, 'blame.line'))
    .toContainEqual({ repoId: REPO.repoId, path: 'c.ts', line: 2, rev: DIFF_RIGHT });

  const sent = (await gitStreamParams(page, 'blame.line')).length;
  await page
    .locator(`[data-testid="repo-diff-editor"] ${part('diff-original')} ${part('editor-lines')}`)
    .click();
  await page.keyboard.press('ArrowDown');
  await settle(page, 'no blame request may follow; spans 3x the debounce', 500);
  expect(await gitStreamParams(page, 'blame.line')).toHaveLength(sent);
});

/** A repo workspace restored onto the HEAD-vs-worktree diff of `c.ts`, blame stream included. */
const openBlameDiff = (relaunch: Relaunch) =>
  relaunch({
    control: [
      { channel: IPC.codeWorkspaceListRepos, response: [REPO] },
      DIFF_SNAP,
      restoredRepoTabs(REPO.id, [{ kind: 'repo-diff', path: 'c.ts', active: true }]),
    ],
    gitStream: blameDiffStream([]),
  });

test('a repo workspace: a HEAD-vs-worktree diff blames the working tree, without a rev', async ({
  relaunch,
}) => {
  const { window: page } = await openBlameDiff(relaunch);

  const modified = page.locator(
    `[data-testid="repo-diff-editor"] ${part('diff-modified')} ${part('editor-lines')}`,
  );
  await expect(modified).toContainText('export const c = 2;');
  await modified.click();
  await page.keyboard.press('ArrowDown');

  await expect(page.locator(part('editor-blame'))).toContainText(DIFF_BLAME.author);
  const sent = await gitStreamParams(page, 'blame.line');
  expect(sent.length).toBeGreaterThan(0);
  for (const params of sent) {
    expect(params).toMatchObject({ repoId: REPO.repoId, path: 'c.ts' });
    expect(params).not.toHaveProperty('rev');
  }
});

test('a repo workspace: the split of a side-by-side diff drags, and a double click halves it', async ({
  relaunch,
}) => {
  const { window: page } = await openBlameDiff(relaunch);

  const editor = '[data-testid="repo-diff-editor"]';
  const modified = page.locator(`${editor} ${part('diff-modified')}`);
  await expect(modified).toContainText('export const c = 2;');
  const sash = page.locator(`${editor} ${part('diff-sash')}`);
  const left = async () => (await modified.boundingBox())?.x ?? 0;
  const halves = await left();

  const from = await center(sash);
  // Monaco draws its sash hover from a token; `resize-handle-color.spec.ts` reads that one.
  const ground = async (of: typeof sash, colour: string) => {
    if (otherDriver(page)) await expect(of).toHaveCSS('background-color', colour);
  };
  await page.mouse.move(from.x, from.y);
  await ground(sash, 'rgb(82, 82, 91)');
  await page.mouse.down();
  await page.mouse.move(from.x + 120, from.y, { steps: 5 });
  await ground(sash.locator('[data-testid="resize-grip-drag"]'), 'rgb(142, 142, 151)');
  await page.mouse.up();
  await expect.poll(async () => Math.abs((await left()) - halves - 120)).toBeLessThan(3);

  await sash.dblclick();
  await expect.poll(async () => Math.abs((await left()) - halves)).toBeLessThan(3);
});

test('a repo workspace: a HEAD-vs-worktree diff reads again when its tab returns', async ({
  relaunch,
}) => {
  const { window: page, control } = await openBlameDiff(relaunch);
  const modified = page.locator(
    `[data-testid="repo-diff-editor"] ${part('diff-modified')} ${part('editor-lines')}`,
  );
  await expect(modified).toContainText('export const c = 2;');

  const first = DIFF_SNAP.response as { worktree: object };
  control.respond(IPC.codeWorkspaceReadDiff, {
    ...first,
    worktree: { ...first.worktree, text: 'export const c = 7;\n' },
  });
  await repoTab(page, 'repo-graph').click();
  await repoTab(page, 'repo-diff').click();

  await expect(modified).toContainText('export const c = 7;');
});

test('a repo workspace: a multi-diff section blames its own file at the diff revision', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({
    control: [
      { channel: IPC.codeWorkspaceListRepos, response: [REPO] },
      restoredRepoTabs(REPO.id, [
        {
          kind: 'repo-multi-diff',
          path: '',
          active: true,
          state: {
            left: DIFF_LEFT,
            right: DIFF_RIGHT,
            leftLabel: 'old',
            rightLabel: 'new',
            files: ['a.ts', 'b.ts'],
          },
        },
      ]),
    ],
    gitStream: blameDiffStream([found(SIDE_OLD), found(SIDE_NEW)]),
  });

  const view = page.locator('[data-testid="repo-multi-diff-view"]');
  await expect(view).toBeVisible();
  await view.locator('[data-testid="repo-multi-diff-toggle"]').nth(1).click();
  const second = view.locator('[data-testid="repo-multi-diff-editor"]').nth(1);
  const modified = second.locator(`${part('diff-modified')} ${part('editor-lines')}`);
  await expect(modified).toContainText('export const c = 4;');
  await modified.click();
  await cursorToLine2(page);

  // Every open section blames its own cursor line, so scope to the section under test.
  await expect(second.locator(part('editor-blame'))).toContainText(DIFF_BLAME.author);
  await expect
    .poll(async () => await gitStreamParams(page, 'blame.line'))
    .toContainEqual({ repoId: REPO.repoId, path: 'b.ts', line: 2, rev: DIFF_RIGHT });
});

test('a repo workspace: a deleted file diff shows its old text with no blame', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({
    control: [
      { channel: IPC.codeWorkspaceListRepos, response: [REPO] },
      restoredRepoTabs(REPO.id, [
        {
          kind: 'repo-diff',
          path: 'c.ts',
          active: true,
          state: { left: DIFF_LEFT, right: DIFF_RIGHT, leftLabel: 'old', rightLabel: 'new' },
        },
      ]),
    ],
    gitStream: blameDiffStream([found(SIDE_OLD), { kind: 'missing' }]),
  });

  await expect(page.locator('[data-testid="repo-diff-deleted"]')).toBeVisible();
  const lines = page.locator(`[data-testid="repo-diff-editor"] ${part('editor-lines')}`);
  await expect(lines).toContainText('export const a = 1;');
  await lines.click();
  await cursorToLine2(page);

  await settle(page, 'no signal says a deleted file is never blamed; spans 3x the debounce', 500);
  expect(await gitStreamRequests(page)).toContain('file.read'); // the mock was live
  expect(await gitStreamParams(page, 'blame.line')).toHaveLength(0);
  await expect(page.locator('[data-testid="blame-status"]')).toHaveCount(0);
});

test('closing the active repo workspace from its row menu falls back to the empty state', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ gitStream: { repoId: REPO.repoId }, control: CONTROL });

  await repoRowById(page, REPO.id).click();
  await expect(repoTab(page, 'repo-graph')).toHaveCount(1);

  await expect(page.locator('[data-testid="workspace-repo-close"]')).toHaveCount(0);

  await page.locator('[data-testid="git-panel-tab-repos"]').click();
  await repoRowById(page, REPO.id).click({ button: 'right' });
  await expect(page.locator('[data-testid="context-menu"]')).toBeVisible();
  await page.locator('[data-testid="menu-item-close"]').click();

  await expect(page.locator('[data-testid="git-start"]')).toBeVisible();
  await expect(repoTab(page, 'repo-graph')).toHaveCount(0);
});

// Expanding lists worktrees without opening the row (the twisty's `@click.stop`); a linked worktree
// click imports it as its own code_repos row first.
test('contract: a repo workspace: expanding a row lists its worktrees, and switching to one opens its own workspace', async ({
  relaunch,
}) => {
  const { window: page, control } = await relaunch({
    control: [
      ...CONTROL,
      {
        channel: IPC.codeWorkspaceImportRepo,
        args: { path: WORKTREE_PATH },
        response: WORKTREE_REPO,
      },
    ],
  });

  await installGitStreamMock(page, REPO.repoId, {
    'repo.open': repoOpenOk(REPO),
    'worktree.list': WORKTREE_LIST_RESULT,
  });

  await repoRowById(page, REPO.id).locator('[data-testid="repo-row-expand"]').click();

  await expect(repoTab(page, 'repo-graph')).toHaveCount(0);

  const worktreeRows = page.locator('[data-testid="repo-worktree-row"]');
  await expect(worktreeRows).toHaveCount(2);
  const linkedRow = page.locator(
    `[data-testid="repo-worktree-row"][data-worktree-path="${WORKTREE_PATH}"]`,
  );
  await expect(linkedRow).toContainText('wt-branch');

  await linkedRow.click();

  expect(
    control
      .log()
      .some(
        (e) =>
          e.channel === IPC.codeWorkspaceImportRepo &&
          JSON.stringify(e.args) === JSON.stringify({ path: WORKTREE_PATH }),
      ),
  ).toBe(true);

  // Without the click-time hint the row flashes for one round trip before RepoWorktreeLinks removes
  // it; toHaveCount(0) catches that.
  const flatDuplicateRow = page.locator(
    `[data-testid="repo-row"][data-repo-id="${WORKTREE_REPO.id}"]`,
  );
  await expect(flatDuplicateRow).toHaveCount(0);

  await page.locator('[data-testid="git-panel-tab-repos"]').click();
  await expect(linkedRow).toHaveAttribute('aria-selected', 'true');
  await expect(repoTab(page, 'repo-graph')).toHaveCount(1);

  await repoRowById(page, REPO.id).locator('[data-testid="repo-row-expand"]').click();
  await expect(page.locator('[data-testid="repo-worktrees"]')).toHaveCount(0);
});

test('a worktree imported in an earlier session lists only under its parent', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({
    control: [
      { channel: IPC.codeWorkspaceListRepos, response: [REPO, WORKTREE_REPO] },
      {
        channel: IPC.codeWorkspaceRepoWorktreeLinks,
        response: [
          { id: REPO.id, parentId: '' },
          { id: WORKTREE_REPO.id, parentId: REPO.id },
        ],
      },
    ],
  });

  await installGitStreamMock(page, REPO.repoId, {
    'repo.open': repoOpenOk(REPO),
    'worktree.list': WORKTREE_LIST_RESULT,
  });

  await expect(page.locator('[data-testid="repo-row"]')).toHaveCount(1);
  await expect(repoRowById(page, REPO.id)).toHaveCount(1);

  await repoRowById(page, REPO.id).locator('[data-testid="repo-row-expand"]').click();
  const worktreeRows = page.locator('[data-testid="repo-worktree-row"]');
  await expect(worktreeRows).toHaveCount(2);
  await expect(worktreeRows.first()).toContainText('main');

  const linkedRow = page.locator(
    `[data-testid="repo-worktree-row"][data-worktree-path="${WORKTREE_PATH}"]`,
  );
  await linkedRow.click({ button: 'right' });
  await expect(page.locator('[data-testid="context-menu"]')).toBeVisible();
  await expect(page.locator('[data-testid="menu-item-remove"]')).toBeVisible();
});

// Without a real answer the mocked call 422s, openTerminalSession marks the session 'failed', and
// terminalCountAtPath excludes it, hiding the indicator.
const TERMINAL_OPEN_OK: ControlSnapshot = {
  channel: IPC.terminalOpen,
  response: { shell: '/bin/zsh' },
};

test("the tab strip's + opens a terminal tab at the active repository's root", async ({
  relaunch,
}) => {
  const { window: page, control } = await relaunch({
    gitStream: { repoId: REPO.repoId },
    control: [...CONTROL, TERMINAL_OPEN_OK],
  });

  await repoRowById(page, REPO.id).click();

  await page.locator('[data-testid="tab-strip-new"]').click();

  const terminalTab = repoTab(page, 'terminal');
  await expect(terminalTab).toHaveCount(1);
  const terminalId = await terminalTab.getAttribute('data-tab-id');
  expect(terminalId).not.toBeNull();

  // terminalOpen is fire-and-forget from mount(), so a synchronous check races it: expect.poll.
  await expect(page.locator(part('terminal-rows'))).toBeVisible();

  await expect
    .poll(() =>
      control
        .log()
        .some(
          (e) =>
            e.channel === IPC.terminalOpen &&
            (e.args as { cwd?: string } | undefined)?.cwd === REPO.root,
        ),
    )
    .toBe(true);

  await emitWailsEvent(page, IPC.terminal, {
    terminalId,
    data: Buffer.from('hello\r\n').toString('base64'),
    end: 7,
    exited: false,
  });
  await expect(page.locator(part('terminal-rows'))).toContainText('hello');
});

test('Shift+Enter in a terminal sends meta-Enter (ESC CR); Cmd+Enter and plain Enter stay CR', async ({
  relaunch,
}) => {
  const { window: page, control } = await relaunch({
    gitStream: { repoId: REPO.repoId },
    control: [...CONTROL, TERMINAL_OPEN_OK, { channel: IPC.terminalWrite, response: null }],
  });

  await repoRowById(page, REPO.id).click();
  await page.locator('[data-testid="tab-strip-new"]').click();
  await expect(page.locator(part('terminal-rows'))).toBeVisible();
  await page.locator(part('terminal-input')).focus();

  const writes = () =>
    control
      .log()
      .filter((e) => e.channel === IPC.terminalWrite)
      .map((e) => (e.args as { data?: string } | undefined)?.data);

  await page.keyboard.press('Meta+Enter');
  await expect.poll(writes).toEqual(['DQ==']);

  await page.keyboard.press('Shift+Enter');
  await expect.poll(writes).toEqual(['DQ==', 'Gw0=']);

  await page.keyboard.press('Enter');
  await expect.poll(writes).toEqual(['DQ==', 'Gw0=', 'DQ==']);
});

test("a worktree row's menu opens a terminal there, and both rows show the indicator", async ({
  relaunch,
}) => {
  const { window: page, control } = await relaunch({ control: [...CONTROL, TERMINAL_OPEN_OK] });

  await installGitStreamMock(page, REPO.repoId, {
    'repo.open': repoOpenOk(REPO),
    'worktree.list': WORKTREE_LIST_RESULT,
  });

  await repoRowById(page, REPO.id).locator('[data-testid="repo-row-expand"]').click();

  const worktreeRows = page.locator('[data-testid="repo-worktree-row"]');
  await expect(worktreeRows).toHaveCount(2);
  const linkedRow = page.locator(
    `[data-testid="repo-worktree-row"][data-worktree-path="${WORKTREE_PATH}"]`,
  );
  const mainRow = page.locator(
    `[data-testid="repo-worktree-row"][data-worktree-path="${REPO.repoId}"]`,
  );

  await linkedRow.click({ button: 'right' });
  const menu = page.locator('[data-testid="context-menu"]');
  await expect(menu).toBeVisible();
  await menu.locator('[data-testid="menu-item-open-terminal"]').click();

  await expect
    .poll(() =>
      control
        .log()
        .some(
          (e) =>
            e.channel === IPC.terminalOpen &&
            (e.args as { cwd?: string } | undefined)?.cwd === WORKTREE_PATH,
        ),
    )
    .toBe(true);

  await page.locator('[data-testid="git-panel-tab-repos"]').click();

  await expect(linkedRow.locator('[data-testid="repo-terminal-indicator"]')).toHaveCount(1);
  await expect(mainRow.locator('[data-testid="repo-terminal-indicator"]')).toHaveCount(0);
  await expect(
    repoRowById(page, REPO.id).locator('[data-testid="repo-terminal-indicator"]'),
  ).toHaveCount(0);
});

// Checked-out branch (RepoHeads) and sort. The mock answers worktree.list linked-first, so
// asserting server order would pass vacuously.
test('every repo row shows its checked-out branch, main worktree first', async ({ relaunch }) => {
  const REPO2 = {
    id: 'repo-2',
    name: 'demo-repo-2',
    root: '/tmp/demo-repo-2',
    repoId: '/tmp/demo-repo-2',
    sortOrder: 2,
    color: 'none',
    createdAt: '2026-01-03T00:00:00.000Z',
    hidden: false,
  };
  const REPO2_SHA = `abc1234${'0'.repeat(33)}`;

  const { window: page } = await relaunch({
    control: [
      { channel: IPC.codeWorkspaceListRepos, response: [REPO, REPO2] },
      {
        channel: IPC.codeWorkspaceRepoHeads,
        args: { ids: null },
        response: [
          { id: REPO.id, head: { kind: 'branch', name: 'main' } },
          { id: REPO2.id, head: { kind: 'detached', sha: REPO2_SHA } },
        ],
      },
    ],
  });

  await installGitStreamMock(page, REPO.repoId, {
    'repo.open': repoOpenOk(REPO),
    'worktree.list': {
      worktrees: [
        {
          path: WORKTREE_PATH,
          head: '1'.repeat(40),
          branch: 'refs/heads/feature',
          isBare: false,
          isDetached: false,
          isMain: false,
          isCurrent: false,
          locked: null,
          prunable: null,
          openElsewhere: false,
        },
        {
          path: REPO.repoId,
          head: '0'.repeat(40),
          branch: 'refs/heads/main',
          isBare: false,
          isDetached: false,
          isMain: true,
          isCurrent: true,
          locked: null,
          prunable: null,
          openElsewhere: false,
        },
      ],
    },
  });

  await expect(repoRowById(page, REPO.id).locator(`${part('repo-head')}`)).toHaveText('main');
  const repo2Row = page.locator(`[data-testid="repo-row"][data-repo-id="${REPO2.id}"]`);
  await expect(repo2Row.locator(`${part('repo-head')}`)).toHaveText('Detached at abc1234');

  await repoRowById(page, REPO.id).locator('[data-testid="repo-row-expand"]').click();
  const worktreeRows = page.locator('[data-testid="repo-worktree-row"]');
  await expect(worktreeRows).toHaveCount(2);
  await expect(worktreeRows.first()).toHaveAttribute('data-worktree-path', REPO.repoId);
  await expect(worktreeRows.first().locator(`${part('worktree-badge')}`)).toHaveText('Main');
});

// `file.read` stays unanswered: section headers render from the tab's file list with no diff editor
// load, which is what this asserts.
test('a repo workspace: "Open all changes" on a commit opens one multi-diff tab listing every changed path', async ({
  relaunch,
}) => {
  const SHA = 'a'.repeat(40);
  const { window: page } = await relaunch({ control: CONTROL });

  const commitDetail = {
    sha: SHA,
    parents: [],
    author: { name: 'Ada Lovelace', email: 'ada@example.com', timestamp: 1_700_000_000 },
    committer: { name: 'Ada Lovelace', email: 'ada@example.com', timestamp: 1_700_000_000 },
    subject: 'Change two files',
    body: '',
    trailers: [],
    signature: { status: 'N', signer: '' },
    decoration: [],
    parentIndex: 0,
    files: [
      {
        kind: 'modified',
        path: 'a.ts',
        originalPath: undefined,
        similarity: undefined,
      },
      {
        kind: 'modified',
        path: 'b.ts',
        originalPath: undefined,
        similarity: undefined,
      },
    ],
  };

  await installGitStreamMock(
    page,
    REPO.repoId,
    {
      'repo.open': {
        kind: 'ok',
        repo: {
          repoId: REPO.repoId,
          root: REPO.root,
          gitDir: `${REPO.root}/.git`,
          commonDir: `${REPO.root}/.git`,
          isBare: false,
          isLinkedWorktree: false,
          head: { kind: 'branch', name: 'main' },
        },
      },
      'commit.detail': commitDetail,
    },
    [buildGraphStreamChunk(REPO.repoId, 0, buildOneCommitChunk(SHA, 'Change two files'))],
  );

  await repoRowById(page, REPO.id).click();
  await expect(page.locator('[data-testid="repo-graph-host"]')).toBeVisible();

  const row = page.locator(`[data-testid="commit-grid"] ${part('grid-row')}[data-row="0"]`);
  await expect(row).toBeVisible();
  await row.click();
  const openAllChanges = page.locator('[data-testid="open-all-changes-button"]');
  await expect(openAllChanges).toBeVisible();

  await expect(repoTab(page, 'repo-multi-diff')).toHaveCount(0);
  await openAllChanges.click();
  await expect(repoTab(page, 'repo-multi-diff')).toHaveCount(1);

  const multiDiffView = page.locator('[data-testid="repo-multi-diff-view"]');
  await expect(multiDiffView).toBeVisible();
  const paths = await multiDiffView.locator(`${part('multi-diff-path-dir')}`).allTextContents();
  expect(paths).toEqual(['a.ts', 'b.ts']);
});

test('the pinned graph tab and a file tab sit vertically centred in the tab-strip bar (P121 T1)', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({
    gitStream: { repoId: REPO.repoId },
    control: [...CONTROL, restoredRepoTabs(REPO.id, [{ kind: 'repo-file', path: 'a.ts' }])],
  });
  await repoRowById(page, REPO.id).click();
  await page.locator('[data-testid="git-panel-tab-repos"]').click();

  const bar = page.locator('[data-testid="tab-strip"]');

  async function assertCentred(tabLocator: import('@workbench/testing/ui/driver/api').UiLocator) {
    const [barBox, tabBox] = await Promise.all([bar.boundingBox(), tabLocator.boundingBox()]);
    if (!barBox || !tabBox) throw new Error('expected both the bar and its tab to be measurable');
    const barBottomInterior = barBox.y + barBox.height;
    const topGap = tabBox.y - barBox.y;
    const bottomGap = barBottomInterior - (tabBox.y + tabBox.height);
    expect(Math.abs(topGap - bottomGap)).toBeLessThanOrEqual(0.5);
  }

  await assertCentred(repoTab(page, 'repo-graph'));

  await assertCentred(repoTab(page, 'repo-file'));
});

test('the Git panel top-level tabs render at 4px radius with normal letter spacing (P121 S1)', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: CONTROL, gitStream: openedRepo(REPO) });
  await repoRowById(page, REPO.id).click();
  await page.locator('[data-testid="git-panel-tab-repos"]').click();

  const repos = page.locator('[data-testid="git-panel-tab-repos"]');
  expect(await style(repos, 'border-radius')).toBe('4px');
  // GPUI text has no letter spacing to set.
  const reposSpacing = await webStyle(repos, 'letter-spacing', 'normal');

  expect(reposSpacing).toBe('normal');
});

test.describe('a repo workspace: graph branch collapse (P93 §8.4)', () => {
  function multiBranchResults(extraResults?: Record<string, unknown>): Record<string, unknown> {
    return {
      'repo.open': {
        kind: 'ok',
        repo: {
          repoId: REPO.repoId,
          root: REPO.root,
          gitDir: `${REPO.root}/.git`,
          commonDir: `${REPO.root}/.git`,
          isBare: false,
          isLinkedWorktree: false,
          head: { kind: 'branch', name: 'main' },
        },
      },
      'refs.list': buildMultiBranchRefsList(),
      ...extraResults,
    };
  }

  async function bootMultiBranchGraph(
    page: import('@workbench/testing/ui/driver/api').UiPage,
    extraResults?: Record<string, unknown>,
    preinstalled = false,
  ): Promise<void> {
    if (!preinstalled) {
      await installGitStreamMock(page, REPO.repoId, multiBranchResults(extraResults), [
        buildGraphStreamChunk(REPO.repoId, 0, buildMultiBranchChunk()),
      ]);
    }
    await repoRowById(page, REPO.id).click();
    if (preinstalled) await repoTab(page, 'repo-graph').click();
    await expect(page.locator('[data-testid="repo-graph-host"]')).toBeVisible();
    await expect(
      page.locator(`[data-testid="commit-grid"] ${part('grid-row')}[data-row="6"]`),
    ).toBeVisible();
  }

  function messageCell(page: import('@workbench/testing/ui/driver/api').UiPage, row: number) {
    return page
      .locator(
        `[data-testid="commit-grid"] ${part('grid-row')}[data-row="${row}"] ${part('grid-cell-message')}`,
      )
      .first();
  }

  test('the default view collapses feature-newer, main and feature-older render in full', async ({
    relaunch,
  }) => {
    const { window: page } = await relaunch({ control: CONTROL });
    await bootMultiBranchGraph(page);

    await expect(messageCell(page, 4)).toContainText('main tip (M0)');
    const placeholder = page.locator(
      `[data-testid="commit-grid"] ${part('grid-row')}[data-row="1"] [data-testid="graph-collapsed-row"]`,
    );
    await expect(placeholder).toHaveCount(1);
    await expect(placeholder).toContainText(
      `${MULTI_BRANCH_FEATURE_NEWER_HIDDEN_COUNT} more commits on ${MULTI_BRANCH_FEATURE_NEWER_NAME}`,
    );
    await expect(
      page.locator(`[data-testid="commit-grid"] ${part('grid-row')}[data-row="7"]`),
    ).toHaveCount(0);
  });

  test('a manual expand and the toolbar collapse-off choice both survive a tab switch and back', async ({
    relaunch,
  }) => {
    const { window: page } = await relaunch({
      control: [...CONTROL, restoredRepoTabs(REPO.id, [{ kind: 'repo-file', path: 'a.ts' }])],
      gitStream: {
        repoId: REPO.repoId,
        extraResults: multiBranchResults(),
        graphStreamChunks: [buildGraphStreamChunk(REPO.repoId, 0, buildMultiBranchChunk())],
      },
    });
    await bootMultiBranchGraph(page, undefined, true);

    await messageCell(page, 1).click();
    await expect(
      page.locator(`[data-testid="commit-grid"] ${part('grid-row')}[data-row="9"]`),
    ).toBeVisible();
    await expect(page.locator('[data-testid="graph-collapse-toggle"]')).toHaveAttribute(
      'aria-pressed',
      'true',
    );
    await page.locator('[data-testid="graph-collapse-toggle"]').click();
    await expect(page.locator('[data-testid="graph-collapse-toggle"]')).toHaveAttribute(
      'aria-pressed',
      'false',
    );

    await expect(repoTab(page, 'repo-file')).toHaveCount(1);
    await repoTab(page, 'repo-file').click();
    await repoTab(page, 'repo-graph').click();

    await expect(
      page.locator(`[data-testid="commit-grid"] ${part('grid-row')}[data-row="9"]`),
    ).toBeVisible();
    await expect(page.locator('[data-testid="graph-collapsed-row"]')).toHaveCount(0);
    await expect(page.locator('[data-testid="graph-collapse-toggle"]')).toHaveAttribute(
      'aria-pressed',
      'false',
    );
  });

  test('a search reveal into a collapsed group expands it and selects the hit', async ({
    relaunch,
  }) => {
    const { window: page } = await relaunch({ control: CONTROL });
    await bootMultiBranchGraph(page);

    await expect(page.locator('[data-testid="graph-collapsed-row"]')).toHaveCount(1);

    await page.locator('[data-testid="search-toggle-button"]').click();
    // The testid lands on the search input's root `<div>`; the `<input>` is nested inside.
    const searchInput = page.locator('[data-testid="search-input"]').getByRole('combobox');
    await expect(searchInput).toBeVisible();
    await searchInput.fill('F2');
    await expect(page.locator('[data-testid="search-count"]')).toBeVisible();
    await searchInput.press('Enter');

    await expect(page.locator('[data-testid="graph-collapsed-row"]')).toHaveCount(0);
    const targetRow = page.locator(`[data-testid="commit-grid"] ${part('grid-row')}[data-row="2"]`);
    await expect(targetRow).toContainText('feature-newer F2');
    await expect(targetRow).toBeVisible();
    await expect(targetRow).toHaveAttribute('aria-selected', 'true');
  });

  test('a lookaround regex search runs the history scan and lists its body hit', async ({
    relaunch,
  }) => {
    const { window: page } = await relaunch({ control: CONTROL });
    await bootMultiBranchGraph(page, {
      'search.run': {
        kind: 'ok',
        hits: [
          {
            sha: 'abcdef0123456789abcdef0123456789abcdef01',
            subject: 'body hit',
            authorName: 'Tester',
            authorEmail: 'tester@example.com',
            authorTime: 1700000000,
            fields: ['body'],
          },
        ],
        total: 1,
        truncated: false,
        scanned: 10,
        complete: true,
      },
    });

    await page.locator('[data-testid="search-toggle-button"]').click();
    await page.locator('[data-testid="search-toggle-regex"]').click();
    await page.locator('[data-testid="search-input"]').getByRole('combobox').fill('F(?=2)');
    await page.locator('[data-testid="search-body-button"]').click();

    await expect(page.locator('[data-testid="search-results"]')).toContainText('body hit');
    await expect(page.locator('[data-testid="search-tail-notice"]')).toHaveCount(0);
    const params = (await gitStreamParams(page, 'search.run')) as {
      query: { text: string; regex: boolean };
    }[];
    expect(params.at(-1)?.query).toMatchObject({ text: 'F(?=2)', regex: true });
  });
});

test('tab strip: drag reorders file tabs; the pinned graph tab never moves (P137)', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({
    gitStream: { repoId: REPO.repoId },
    control: [
      ...CONTROL,
      restoredRepoTabs(REPO.id, [
        { kind: 'repo-file', path: 'a.ts' },
        { kind: 'repo-file', path: 'b.ts', active: true },
      ]),
    ],
  });
  await repoRowById(page, REPO.id).click();

  const row = page.locator('[data-testid="tab-strip-row"] [data-testid="tab"]');
  await expect(row).toHaveCount(2);
  const rowOrder = async () => (await row.allTextContents()).map((text) => text.trim());
  await expect
    .poll(rowOrder)
    .toEqual([expect.stringContaining('a.ts'), expect.stringContaining('b.ts')]);
  const graphChip = page.locator('[data-testid="tab-strip-pinned"] [data-testid="tab"]');
  await expect(graphChip).toHaveCount(1);

  await dragTab(page, row.nth(1), row.nth(0));
  await expect
    .poll(rowOrder)
    .toEqual([expect.stringContaining('b.ts'), expect.stringContaining('a.ts')]);

  // A drag from the pinned chip moves nothing; a file tab dragged over it never displaces the
  // pinned slot.
  await dragTab(page, graphChip, row.nth(1));
  await expect
    .poll(rowOrder)
    .toEqual([expect.stringContaining('b.ts'), expect.stringContaining('a.ts')]);
  await dragTab(page, row.nth(1), graphChip);
  await expect(row).toHaveCount(2);
  await expect(graphChip).toHaveCount(1);
  await expect(graphChip).toHaveAttribute('data-tab-kind', 'repo-graph');
  await expect(
    page.locator('[data-testid="tab-strip-row"] [data-tab-kind="repo-graph"]'),
  ).toHaveCount(0);
});
