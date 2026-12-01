import { describe, expect, test } from 'bun:test';
import type { InProgressOperation, StashEntry } from '@kira/git-ipc';
import {
  buildGlobalStashMenu,
  buildReadOnlyRowMenu,
  buildRefMenu,
  buildRowMenu,
  buildStashMenu,
  type RefMenuContext,
} from './rowMenuModel.ts';

// P76 §12.2: worktreeAdd is not in GATED_OP_KINDS — an operation in progress must not disable
// createWorktreeHere, unlike every gatedItem in these same menus.
const MERGE_IN_PROGRESS: InProgressOperation = {
  kind: 'merge',
  otherSha: 'a'.repeat(40),
  headName: undefined,
  conflictedPaths: [],
  canContinue: true,
  canAbort: true,
  isSequence: false,
  unmergedCount: 0,
  canSkip: false,
};

function stashFixture(overrides: Partial<StashEntry> = {}): StashEntry {
  return {
    index: 0,
    sha: 'a'.repeat(40),
    baseSha: 'b'.repeat(40),
    baseSubject: 'base subject',
    indexSha: 'c'.repeat(40),
    untrackedSha: undefined,
    message: 'On main: my label',
    branch: 'main',
    timestamp: 1700000000,
    fileCount: 1,
    includedUntracked: false,
    scope: 'stack',
    ref: '',
    ...overrides,
  };
}

describe('buildStashMenu — G28 D5 cross-branch behavior', () => {
  test('Pop is present for a same-branch entry, labelled plain "Apply"', () => {
    const sections = buildStashMenu(null, stashFixture({ branch: 'main' }), 'main');
    const ids = sections[0]?.items.map((i) => i.id);
    expect(ids).toEqual([
      'stashApply',
      'stashPop',
      'stashDrop',
      'stashBranch',
      'stashSaveGlobal',
      'stashShow',
    ]);
    expect(sections[0]?.items[0]?.label).toBe('Apply');
  });

  test('Pop is absent for a cross-branch entry, and Apply is labelled with the origin', () => {
    const sections = buildStashMenu(null, stashFixture({ branch: 'main' }), 'feature');
    const ids = sections[0]?.items.map((i) => i.id);
    expect(ids).toEqual(['stashApply', 'stashDrop', 'stashBranch', 'stashSaveGlobal', 'stashShow']);
    expect(sections[0]?.items[0]?.label).toBe('Apply here (from main)');
  });

  test('a detached-HEAD stash (no origin branch) keeps Pop and plain "Apply"', () => {
    const sections = buildStashMenu(null, stashFixture({ branch: null }), 'feature');
    const ids = sections[0]?.items.map((i) => i.id);
    expect(ids).toContain('stashPop');
    expect(sections[0]?.items[0]?.label).toBe('Apply');
  });
});

describe('buildGlobalStashMenu — D12/D13 never contains stashPop or stashDrop', () => {
  test('offers exactly Apply/Branch/Show/Remove, in that order', () => {
    const sections = buildGlobalStashMenu(null, stashFixture({ scope: 'global' }), 'feature');
    const ids = sections[0]?.items.map((i) => i.id);
    expect(ids).toEqual(['stashApply', 'stashBranch', 'stashShow', 'globalStashRemove']);
  });

  test('never contains stashPop or stashDrop, regardless of branch', () => {
    for (const currentBranch of ['main', 'feature', null]) {
      const sections = buildGlobalStashMenu(null, stashFixture({ scope: 'global' }), currentBranch);
      const ids = sections[0]?.items.map((i) => i.id) ?? [];
      expect(ids).not.toContain('stashPop');
      expect(ids).not.toContain('stashDrop');
    }
  });

  test('cross-branch Apply label applies here too', () => {
    const sections = buildGlobalStashMenu(
      null,
      stashFixture({ scope: 'global', branch: 'main' }),
      'feature',
    );
    expect(sections[0]?.items[0]?.label).toBe('Apply here (from main)');
  });
});

// tagPush/tagDeleteRemote are the two OpRequest kinds the server has never served (RunOp's write
// path has no askpass wiring) — the row menu used to offer them enabled anyway, so a click always
// rejected silently (no toast, no announcement). Disabled with a visible reason until the
// server-side move to remote.run lands.
function branchCtx(overrides: Partial<RefMenuContext> = {}): RefMenuContext {
  return {
    kind: 'branch',
    shortName: 'feat1',
    isHead: false,
    knownRemotes: [],
    inProgress: null,
    ...overrides,
  };
}

describe('buildRefMenu — tag remote actions are disabled, not silently broken', () => {
  test('Push to <remote> and Delete on <remote> are disabled with a reason, for every known remote', () => {
    const sections = buildRefMenu(branchCtx({ kind: 'tag', knownRemotes: ['origin', 'upstream'] }));
    const items = sections[0]?.items ?? [];
    for (const remote of ['origin', 'upstream']) {
      const push = items.find((i) => i.id === `pushRef:${remote}`);
      const del = items.find((i) => i.id === `deleteRemoteRef:${remote}`);
      expect(push?.disabled).toBe(true);
      expect(push?.disabledReason).toBeTruthy();
      expect(del?.disabled).toBe(true);
      expect(del?.disabledReason).toBeTruthy();
    }
  });

  test('no known remotes -> neither item appears at all', () => {
    const sections = buildRefMenu(branchCtx({ kind: 'tag', knownRemotes: [] }));
    const ids = sections[0]?.items.map((i) => i.id) ?? [];
    expect(ids.some((id) => id.startsWith('pushRef:') || id.startsWith('deleteRemoteRef:'))).toBe(
      false,
    );
  });
});

// createWorktreeHere is un-gated (plainItem, not gatedItem) — present and enabled on
// branch/remoteBranch rows and the commit row menu even mid-operation, absent for a tag (a
// tag is a point, its own commit row already offers the detached item), and absent from every
// read-only builder (it is a write).
describe('createWorktreeHere — un-gated, offered on branch/remoteBranch/commit rows only', () => {
  test('present and enabled on a branch row even with an operation in progress', () => {
    const sections = buildRefMenu(branchCtx({ inProgress: MERGE_IN_PROGRESS }));
    const item = sections[0]?.items.find((i) => i.id === 'createWorktreeHere');
    expect(item?.disabled).toBe(false);
  });

  test('present and enabled on a remoteBranch row even with an operation in progress', () => {
    const sections = buildRefMenu(
      branchCtx({ kind: 'remoteBranch', inProgress: MERGE_IN_PROGRESS }),
    );
    const item = sections[0]?.items.find((i) => i.id === 'createWorktreeHere');
    expect(item?.disabled).toBe(false);
  });

  test('absent for a tag row', () => {
    const sections = buildRefMenu(branchCtx({ kind: 'tag' }));
    const ids = sections.flatMap((s) => s.items.map((i) => i.id));
    expect(ids).not.toContain('createWorktreeHere');
  });

  test('present in the commit row menu', () => {
    const sections = buildRowMenu({
      sha: 'a'.repeat(40),
      decorations: [],
      inProgress: MERGE_IN_PROGRESS,
    });
    const item = sections[0]?.items.find((i) => i.id === 'createWorktreeHere');
    expect(item?.disabled).toBe(false);
  });

  test('absent from buildReadOnlyRowMenu', () => {
    const rowIds = buildReadOnlyRowMenu().flatMap((s) => s.items.map((i) => i.id));
    expect(rowIds).not.toContain('createWorktreeHere');
  });
});

// The three read-only builders must never emit an item whose id maps to
// an OpRequest kind (or, for a ref, anything the picker/graph would otherwise wire to a write) —
// UI layer 3 of the read-only boundary. The Go allowlist (gitstream_test.go) is what
// enforces the boundary; these three cases pin that this layer stays honest with it.
const WRITE_CAPABLE_ROW_IDS = [
  'checkoutDetached',
  'createBranchHere',
  'createTagHere',
  'createWorktreeHere',
  'revertThisCommit',
  'resetToThisCommit',
  'cherryPickThisCommit',
];

describe('C10 read-only menu builders emit no write-capable item', () => {
  test('buildReadOnlyRowMenu: only Copy SHA / Copy commit message', () => {
    const sections = buildReadOnlyRowMenu();
    const ids = sections.flatMap((s) => s.items.map((i) => i.id));
    expect(ids).toEqual(['copySha', 'copyMessage']);
    for (const writeId of WRITE_CAPABLE_ROW_IDS) {
      expect(ids).not.toContain(writeId);
    }
  });
});
