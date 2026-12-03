import { describe, expect, test } from 'bun:test';
import type { GitStatus, RepoSummary } from '@kira/git-ipc';
import { deferred } from '@workbench/testing/unit/async';
import { BridgeClient } from '../bridge/client.ts';
import { FakeTransport } from '../testing/fakeTransport.ts';
import { RepoState } from './repo.ts';

const GIT_OK: GitStatus = { kind: 'ok', path: '/usr/bin/git', version: '2.44.0' };

function repoSummary(repoId: string): RepoSummary {
  return {
    repoId,
    root: repoId,
    gitDir: `${repoId}/.git`,
    commonDir: `${repoId}/.git`,
    isBare: false,
    isLinkedWorktree: false,
    head: { kind: 'branch', name: 'main' },
  };
}

// App.vue has several paths (worktree switch, reveal-in-graph, reconnect, bootstrap loop, `NoRepositoryPanel` pick)
// calling `RepoState.open()`; overlapping opens must not be last-response-wins, which could show repo A's summary
// over repo B's graph stream.
describe('RepoState — P108 F4 overlapping open() calls', () => {
  test('an older open() reply that resolves after a newer one is superseded, not applied', async () => {
    const transport = new FakeTransport();
    const bridge = new BridgeClient(transport);
    const repo = new RepoState(bridge, GIT_OK);

    const first = deferred<{ kind: 'ok'; repo: RepoSummary }>();
    const second = deferred<{ kind: 'ok'; repo: RepoSummary }>();
    let call = 0;
    transport.onRequest = () => {
      call++;
      return call === 1 ? first.promise : second.promise;
    };

    // Two opens fire back to back (e.g. a quick double worktree switch) before either request
    // has settled.
    const openA = repo.open('/repos/a');
    const openB = repo.open('/repos/b');
    expect(repo.opening.value).toBe(true);

    // The OLDER request (A) resolves AFTER the newer one (B) — exactly the race the finding
    // names.
    second.resolve({ kind: 'ok', repo: repoSummary('/repos/b') });
    const outcomeB = await openB;
    expect(outcomeB.kind).toBe('ok');
    expect(repo.activeRepo.value?.repoId).toBe('/repos/b');

    first.resolve({ kind: 'ok', repo: repoSummary('/repos/a') });
    const outcomeA = await openA;

    // The stale reply for A resolves as 'superseded', so `handleRepoOpened` is never called for it and `activeRepo`
    // stays as B set it.
    expect(outcomeA.kind).toBe('superseded');
    expect(repo.activeRepo.value?.repoId).toBe('/repos/b');
    expect(repo.opening.value).toBe(false);

    repo.dispose();
  });

  test('opening clears once the single call in flight resolves', async () => {
    const transport = new FakeTransport();
    const bridge = new BridgeClient(transport);
    const repo = new RepoState(bridge, GIT_OK);
    transport.onRequest = () => ({ kind: 'ok' as const, repo: repoSummary('/repos/a') });

    expect(repo.opening.value).toBe(false);
    await repo.open('/repos/a');
    expect(repo.opening.value).toBe(false);
    expect(repo.activeRepo.value?.repoId).toBe('/repos/a');

    repo.dispose();
  });
});
