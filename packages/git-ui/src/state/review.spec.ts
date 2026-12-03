import { describe, expect, test } from 'bun:test';
import type { BaseResolution } from '@kira/git-ipc';
import { sleep } from '@workbench/testing/unit/async';
import { BridgeClient } from '../bridge/client.ts';
import { ReviewSessionState } from './review.ts';

const REPO_A = '/repos/a';
const BRANCH = 'feature';

function emptyResolution(base: string): BaseResolution {
  return {
    branch: BRANCH,
    base,
    reason: 'defaultBranch',
    range: { kind: 'empty' },
    candidates: [],
  };
}

type ResolveBaseParams = { repoId: string; branch: string; base?: string };

/** Every `review.resolveBase` hangs until settled by call order, so a background
 * `#checkForChange()` stays in flight while `setBase` resolves first. */
class ReviewRaceTransport {
  readonly resolveBaseCalls: Array<{
    params: ResolveBaseParams;
    settle: (result: BaseResolution) => void;
  }> = [];
  #handlers = new Map<string, Set<(payload: unknown) => void>>();

  request(method: string, params: unknown): Promise<unknown> {
    if (method !== 'review.resolveBase') {
      return Promise.reject(new Error(`ReviewRaceTransport: unscripted request '${method}'`));
    }
    return new Promise((resolve) => {
      this.resolveBaseCalls.push({
        params: params as ResolveBaseParams,
        settle: resolve as (result: BaseResolution) => void,
      });
    });
  }

  on(method: string, handler: (payload: unknown) => void): () => void {
    let set = this.#handlers.get(method);
    if (!set) {
      set = new Set();
      this.#handlers.set(method, set);
    }
    set.add(handler);
    return () => set?.delete(handler);
  }

  emit(method: string, payload: unknown): void {
    for (const handler of this.#handlers.get(method) ?? []) handler(payload);
  }

  stream(): Promise<void> {
    return Promise.reject(new Error('ReviewRaceTransport: stream not used by this test'));
  }

  dispose(): void {}
}

describe('ReviewSessionState — F8 #checkForChange race', () => {
  test('a background re-resolve that settles AFTER a real setBase never flags a stale banner nor reverts the base', async () => {
    // biome-ignore lint/suspicious/noExplicitAny: the fake only implements the subset of Transport this test drives.
    const transport = new ReviewRaceTransport() as any;
    const bridge = new BridgeClient(transport);
    const review = new ReviewSessionState(bridge);

    const setTargetPromise = review.setTarget(REPO_A, BRANCH);
    await sleep();
    expect(transport.resolveBaseCalls).toHaveLength(1);
    transport.resolveBaseCalls[0]?.settle(emptyResolution('main'));
    await setTargetPromise;
    expect(review.resolution.value?.base).toBe('main');
    const resolutionAfterSetTarget = review.resolution.value;

    transport.emit('repo.changed', { repoId: REPO_A, kind: 'refsChanged' });
    await sleep();
    expect(transport.resolveBaseCalls).toHaveLength(2);

    const setBasePromise = review.setBase('develop');
    await sleep();
    expect(transport.resolveBaseCalls).toHaveLength(3);
    transport.resolveBaseCalls[2]?.settle(emptyResolution('develop'));
    await setBasePromise;
    expect(review.resolution.value?.base).toBe('develop');
    expect(review.resolution.value).not.toBe(resolutionAfterSetTarget);

    // A stale check settling with a differing answer must not flag the stale-review banner, whose
    // click would discard the user's 'develop' choice.
    transport.resolveBaseCalls[1]?.settle(emptyResolution('release'));
    await sleep();

    expect(review.staleReview.value).toBe(false);
    expect(review.resolution.value?.base).toBe('develop');

    review.dispose();
  });
});
