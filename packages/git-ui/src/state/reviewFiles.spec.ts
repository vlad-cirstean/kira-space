import { describe, expect, test } from 'bun:test';
import type { FileChange } from '@kira/git-ipc';
import { sleep } from '@workbench/testing/unit/async';
import { BridgeClient } from '../bridge/client.ts';
import { FakeTransport } from '../testing/fakeTransport.ts';
import { ReviewFilesState } from './reviewFiles.ts';

function fileChange(path: string): FileChange {
  return {
    kind: 'modified',
    path,
    originalPath: undefined,
    similarity: undefined,
  };
}

const REPO = '/repos/a';
const BRANCH = 'feature';
const BASE = 'main';

// `#openInEditor` must read the clicked file's `entry.review.reviewedAtSha`, not the shared `reviewedAtSha` ref
// written by the concurrent `#loadDiff`: selecting a.ts then b.ts in `sinceReview` mode otherwise diffed against a
// stale sha.
describe('ReviewFilesState — sinceReview mode opens each file against its own reviewedAtSha', () => {
  test('selecting two files in turn opens each against its own reviewedAtSha, never a stale one', async () => {
    const transport = new FakeTransport();
    const bridge = new BridgeClient(transport);
    const state = new ReviewFilesState(bridge);

    const openRangeDiffCalls: Array<{ path: string; leftRev: string; leftLabel: string }> = [];
    transport.onRequest = (method, params) => {
      if (method === 'review.files') {
        return {
          branchTip: 'tip-sha',
          mergeBase: 'merge-base-sha',
          files: [
            {
              change: fileChange('a.ts'),
              review: {
                kind: 'full',
                changedSinceReview: true,
                reviewedAt: 1000,
                reviewedAtSha: 'a-reviewed-sha',
              },
            },
            {
              change: fileChange('b.ts'),
              review: {
                kind: 'full',
                changedSinceReview: true,
                reviewedAt: 2000,
                reviewedAtSha: 'b-reviewed-sha',
              },
            },
          ],
        };
      }
      if (method === 'review.fileDiff') {
        const { path } = params as { path: string };
        return {
          path,
          deltaSource: 'exact',
          body: { kind: 'text', hunks: [] },
          reviewedRanges: [],
          lineCount: 10,
          reviewedAtSha: path === 'a.ts' ? 'a-reviewed-sha' : 'b-reviewed-sha',
        };
      }
      if (method === 'editor.openRangeDiff') {
        const p = params as { path: string; leftRev: string; leftLabel: string };
        openRangeDiffCalls.push({ path: p.path, leftRev: p.leftRev, leftLabel: p.leftLabel });
        return undefined;
      }
      throw new Error(`unscripted request: ${method}`);
    };

    state.setTarget({ repoId: REPO, branch: BRANCH, base: BASE });
    await sleep();
    expect(state.diffMode.value).toBe('sinceReview');

    state.selectFile('a.ts');
    await sleep();

    state.selectFile('b.ts');
    await sleep();

    expect(openRangeDiffCalls).toEqual([
      { path: 'a.ts', leftRev: 'a-reviewed-sha', leftLabel: 'Your last review' },
      { path: 'b.ts', leftRev: 'b-reviewed-sha', leftLabel: 'Your last review' },
    ]);
  });
});

// mark()'s `finally` clears `pending` only when `#target` still equals the starting target. A setTarget during a
// mark() swaps it, and the pane-wide `pending` would stay latched, killing every review checkbox until reload.
describe('ReviewFilesState — pending never latches across a setTarget while a mark() is in flight', () => {
  test('setTarget clears pending even when a prior mark() never resolves', async () => {
    const transport = new FakeTransport();
    const bridge = new BridgeClient(transport);
    const state = new ReviewFilesState(bridge);

    let resolveMark: ((v: unknown) => void) | undefined;
    transport.onRequest = (method) => {
      if (method === 'review.files') {
        return { branchTip: 'tip', mergeBase: 'base', files: [] };
      }
      if (method === 'review.mark') {
        return new Promise((resolve) => {
          resolveMark = resolve;
        });
      }
      throw new Error(`unscripted request: ${method}`);
    };

    state.setTarget({ repoId: REPO, branch: BRANCH, base: BASE });
    await sleep();

    void state.mark('a.ts', true);
    await sleep();
    expect(state.pending.value).toBe(true);

    // A base-resolution change (or Refresh review, or the stale-review banner) lands a fresh
    // target while the mark() above is still hanging — resolveMark is deliberately never called.
    state.setTarget({ repoId: REPO, branch: BRANCH, base: 'a-different-base' });
    await sleep();

    expect(state.pending.value).toBe(false);

    // The panel must be usable again: a fresh mark() must reach the transport, not bounce off a stale in-flight
    // guard.
    const markCallsBefore = transport.calls.filter((c) => c.method === 'review.mark').length;
    void state.mark('b.ts', true);
    await sleep();
    expect(transport.calls.filter((c) => c.method === 'review.mark').length).toBe(
      markCallsBefore + 1,
    );

    resolveMark?.({
      review: { kind: 'full', changedSinceReview: false, reviewedAt: 0, reviewedAtSha: 's' },
    });
  });
});

// mark() must catch a rejection: callers use `void mark(...)`, so a rejection became an unhandled rejection with
// nothing user-visible and the checkbox silently reverted.
describe('ReviewFilesState — a failed mark() surfaces on markError instead of vanishing', () => {
  test('a rejected review.mark sets markError and clears pending, without throwing out of mark()', async () => {
    const transport = new FakeTransport();
    const bridge = new BridgeClient(transport);
    const state = new ReviewFilesState(bridge);

    transport.onRequest = (method) => {
      if (method === 'review.files') {
        return { branchTip: 'tip', mergeBase: 'base', files: [] };
      }
      if (method === 'review.mark') {
        throw new Error('disk full');
      }
      throw new Error(`unscripted request: ${method}`);
    };

    state.setTarget({ repoId: REPO, branch: BRANCH, base: BASE });
    await sleep();
    expect(state.markError.value).toBeUndefined();

    // Awaited directly (callers use `void`) to prove the promise never rejects and only markError is set.
    await state.mark('a.ts', true);

    expect(state.markError.value).toBe('disk full');
    expect(state.pending.value).toBe(false);
  });

  test('a subsequent successful mark() clears a previous markError', async () => {
    const transport = new FakeTransport();
    const bridge = new BridgeClient(transport);
    const state = new ReviewFilesState(bridge);

    let failNext = true;
    transport.onRequest = (method) => {
      if (method === 'review.files') {
        return { branchTip: 'tip', mergeBase: 'base', files: [] };
      }
      if (method === 'review.mark') {
        if (failNext) throw new Error('disk full');
        return {
          review: { kind: 'full', changedSinceReview: false, reviewedAt: 0, reviewedAtSha: 's' },
        };
      }
      throw new Error(`unscripted request: ${method}`);
    };

    state.setTarget({ repoId: REPO, branch: BRANCH, base: BASE });
    await sleep();

    await state.mark('a.ts', true);
    expect(state.markError.value).toBe('disk full');

    failNext = false;
    await state.mark('a.ts', true);
    expect(state.markError.value).toBeUndefined();
  });

  test('setTarget clears a stale markError from the previous target', async () => {
    const transport = new FakeTransport();
    const bridge = new BridgeClient(transport);
    const state = new ReviewFilesState(bridge);

    transport.onRequest = (method) => {
      if (method === 'review.files') {
        return { branchTip: 'tip', mergeBase: 'base', files: [] };
      }
      if (method === 'review.mark') {
        throw new Error('disk full');
      }
      throw new Error(`unscripted request: ${method}`);
    };

    state.setTarget({ repoId: REPO, branch: BRANCH, base: BASE });
    await sleep();
    await state.mark('a.ts', true);
    expect(state.markError.value).toBe('disk full');

    state.setTarget({ repoId: REPO, branch: BRANCH, base: 'a-different-base' });
    await sleep();
    expect(state.markError.value).toBeUndefined();
  });
});

// P168 Part 18 F9: a mark made while another is in flight used to be dropped silently.
describe('ReviewFilesState — marks queue instead of dropping', () => {
  test('a second mark during an in-flight one is sent after it, in order', async () => {
    const transport = new FakeTransport();
    const bridge = new BridgeClient(transport);
    const state = new ReviewFilesState(bridge);
    const resolvers: Array<() => void> = [];
    transport.onRequest = (method, params) => {
      if (method === 'review.files') return { files: [], branchTip: 't', mergeBase: 'm' };
      if (method === 'review.mark') {
        const { path } = params as { path: string };
        return new Promise((resolve) => {
          resolvers.push(() => resolve({ review: { path } }));
        });
      }
      throw new Error(`unscripted request: ${method}`);
    };
    state.setTarget({ repoId: REPO, branch: BRANCH, base: BASE });
    await sleep();
    const first = state.mark('a.ts', true);
    const second = state.mark('b.ts', true);
    await sleep();
    expect(transport.calls.filter((c) => c.method === 'review.mark')).toHaveLength(1);
    resolvers[0]?.();
    await first;
    await sleep();
    expect(transport.calls.filter((c) => c.method === 'review.mark')).toHaveLength(2);
    expect(state.pending.value).toBe(true);
    resolvers[1]?.();
    await second;
    expect(state.pending.value).toBe(false);
  });
});
