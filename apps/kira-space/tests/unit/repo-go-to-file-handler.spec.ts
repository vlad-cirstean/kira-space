// hostHandlers.ts's 'editor.goToFile' — composes file.goToTarget's three outcomes onto
// openRepoFileTab plus @kira/git-core's mapLineAcrossDiff.
import '@workbench/testing/unit/window';

import { describe, expect, test } from 'bun:test';
import { restoreAfterEach } from '@workbench/testing/unit/restoreAfterEach';
import { setActivePinia } from 'pinia';
import type { Transport } from '../../../../packages/git-ipc/src/transport';

const { control } = await import('../../frontend/src/bridge/control');
(control as unknown as { tabsSave: typeof control.tabsSave }).tabsSave = () => Promise.resolve();
restoreAfterEach(control);

const { asRepoFileTab } = await import('../../frontend/src/state/tabDomain');
const { repoWorkspaceKey } = await import('../../frontend/src/state/workspace');
const { pinia } = await import('../../frontend/src/state/pinia');
setActivePinia(pinia);
const { useCodeReposStore } = await import('../../frontend/src/state/coderepos');
const { useTabsStore } = await import('../../frontend/src/state/tabs');
const tabsStore = useTabsStore();
const { createHostHandlers } = await import('../../frontend/src/repo/git/hostHandlers');

let repoCounter = 0;
function freshRepoPair(): { codeRepoId: string; gitRepoId: string } {
  repoCounter += 1;
  const codeRepoId = `code-repo-${repoCounter}`;
  const gitRepoId = `/repos/git-repo-${repoCounter}`;
  useCodeReposStore().records.push({
    id: codeRepoId,
    name: `repo ${repoCounter}`,
    root: `/repos/root-${repoCounter}`,
    repoId: gitRepoId,
    sortOrder: repoCounter,
    color: 'none',
    createdAt: '2024-01-01T00:00:00Z',
    hidden: false,
  });
  return { codeRepoId, gitRepoId };
}

// Only 'file.goToTarget' is exercised; anything else is a test mistake.
function handlersWithGoToTarget(result: unknown) {
  const remoteRequest = (async (method: string) => {
    if (method !== 'file.goToTarget') throw new Error(`unexpected remoteRequest: ${method}`);
    return result;
  }) as Transport['request'];
  return createHostHandlers({
    remoteRequest,
    codeRepoId: 'unused-in-these-tests',
    emitLocal: () => false,
  });
}

describe("P74 §7.2: editor.goToFile's three outcomes", () => {
  test('live, no hunks: opens the worktree file at the requested line unchanged', async () => {
    const { codeRepoId, gitRepoId } = freshRepoPair();
    const handlers = handlersWithGoToTarget({
      kind: 'live',
      absPath: '/abs/src/app.ts',
      hunks: null,
    });

    const outcome = await handlers['editor.goToFile']?.(
      { repoId: gitRepoId, rev: 'deadbeef', path: 'src/app.ts', line: 42 },
      undefined,
    );

    expect(outcome).toEqual({ kind: 'liveFile', path: 'src/app.ts', line: 42 });
    const ws = repoWorkspaceKey(codeRepoId);
    const tab = tabsStore.tabs.find(
      (t) => (t.workspaceId ?? null) === ws && t.path === 'src/app.ts',
    );
    const file = tab ? asRepoFileTab(tab) : null;
    expect(file?.state.rev ?? null).toBeNull();
    expect(file?.state.revealLine).toBe(42);
  });

  test('live, with hunks: re-maps the requested line across the commit-to-worktree drift', async () => {
    const { gitRepoId } = freshRepoPair();
    const hunks = [{ oldStart: 1, oldLines: 1, newStart: 1, newLines: 3, heading: '', lines: [] }];
    const handlers = handlersWithGoToTarget({ kind: 'live', absPath: '/abs/src/app.ts', hunks });

    const outcome = await handlers['editor.goToFile']?.(
      { repoId: gitRepoId, rev: 'deadbeef', path: 'src/app.ts', line: 10 },
      undefined,
    );

    expect(outcome).toEqual({ kind: 'liveFile', path: 'src/app.ts', line: 12 });
  });

  test('historical: opens a read-only tab at the resolved rev/path, line unchanged', async () => {
    const { codeRepoId, gitRepoId } = freshRepoPair();
    const rev = 'a'.repeat(40);
    // The resolved path can differ from the request's (rename across history); the tab opens
    // target.path.
    const handlers = handlersWithGoToTarget({ kind: 'historical', rev, path: 'src/renamed.ts' });

    const outcome = await handlers['editor.goToFile']?.(
      { repoId: gitRepoId, rev, path: 'src/old-name.ts', line: 7 },
      undefined,
    );

    expect(outcome).toEqual({ kind: 'virtualBlob', path: 'src/renamed.ts', rev, line: 7 });
    const ws = repoWorkspaceKey(codeRepoId);
    const tab = tabsStore.tabs.find(
      (t) => (t.workspaceId ?? null) === ws && t.path === 'src/renamed.ts',
    );
    const file = tab ? asRepoFileTab(tab) : null;
    expect(file?.state.rev).toBe(rev);
    expect(file?.state.revealLine).toBe(7);
  });

  test('unavailable: passes the reason through and opens no tab', async () => {
    const { codeRepoId, gitRepoId } = freshRepoPair();
    const ws = repoWorkspaceKey(codeRepoId);
    const tabCountBefore = tabsStore.tabs.filter((t) => (t.workspaceId ?? null) === ws).length;
    const handlers = handlersWithGoToTarget({ kind: 'unavailable', reason: 'notInRevision' });

    const outcome = await handlers['editor.goToFile']?.(
      { repoId: gitRepoId, rev: 'deadbeef', path: 'gone.ts', line: 1 },
      undefined,
    );

    expect(outcome).toEqual({ kind: 'unavailable', reason: 'notInRevision' });
    expect(tabsStore.tabs.filter((t) => (t.workspaceId ?? null) === ws).length).toBe(
      tabCountBefore,
    );
  });

  test('an unknown git repoId throws rather than guessing a code repo', async () => {
    const handlers = handlersWithGoToTarget({ kind: 'live', absPath: '/abs/x', hunks: null });
    await expect(
      handlers['editor.goToFile']?.(
        { repoId: '/repos/never-registered', rev: 'deadbeef', path: 'x.ts', line: 1 },
        undefined,
      ),
    ).rejects.toThrow(/unknown git repoId/);
  });
});

describe('editor.goToFile through a registered route', () => {
  test('a surface route resolves and opens the file instead of the repo tabs', async () => {
    const { gitRepoId } = freshRepoPair();
    const { setGoToFileRoute } = await import('../../frontend/src/repo/git/hostHandlers');
    const opened: [string, number][] = [];
    setGoToFileRoute({
      gitRepoId,
      resolve: async () => ({ kind: 'live', absPath: '/wt/a.ts', hunks: null }),
      openLive: async (path, line) => {
        opened.push([path, line]);
      },
    });
    try {
      const handlers = handlersWithGoToTarget({ kind: 'unavailable', reason: 'remote used' });
      const outcome = await handlers['editor.goToFile']?.(
        { repoId: gitRepoId, rev: 'deadbeef', path: 'a.ts', line: 4 },
        undefined,
      );
      expect(outcome).toEqual({ kind: 'liveFile', path: 'a.ts', line: 4 });
      expect(opened).toEqual([['a.ts', 4]]);
      await expect(
        handlers['editor.goToFile']?.(
          { repoId: gitRepoId, rev: 'deadbeef', path: 'a.ts', line: 4 },
          AbortSignal.abort(),
        ),
      ).rejects.toBeDefined();
    } finally {
      setGoToFileRoute(null);
    }
  });
});
