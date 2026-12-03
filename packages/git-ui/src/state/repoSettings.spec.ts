import { describe, expect, test } from 'bun:test';
import { SETTINGS } from '@kira/git-core';
import type { RepoSettingsSnapshot } from '@kira/git-ipc';
import { sleep } from '@workbench/testing/unit/async';
import { BridgeClient } from '../bridge/client.ts';
import { FakeTransport } from '../testing/fakeTransport.ts';
import { RepoSettingsState } from './repoSettings.ts';

function defaultSnapshot(): RepoSettingsSnapshot {
  return {
    'kiraSpace.graph.pageSize': SETTINGS['kiraSpace.graph.pageSize'].default,
    'kiraSpace.graph.scope': SETTINGS['kiraSpace.graph.scope'].default,
    'kiraSpace.stash.showInGraph': SETTINGS['kiraSpace.stash.showInGraph'].default,
    'kiraSpace.stash.includeUntracked': SETTINGS['kiraSpace.stash.includeUntracked'].default,
    'kiraSpace.review.baseCandidates': SETTINGS['kiraSpace.review.baseCandidates'].default,
    'kiraSpace.pull.strategy': SETTINGS['kiraSpace.pull.strategy'].default,
    'kiraSpace.gitHost.provider': SETTINGS['kiraSpace.gitHost.provider'].default,
    'kiraSpace.worktree.prepareScript': SETTINGS['kiraSpace.worktree.prepareScript'].default,
    'kiraSpace.worktree.basePath': SETTINGS['kiraSpace.worktree.basePath'].default,
    'kiraSpace.checkout.autoStash': SETTINGS['kiraSpace.checkout.autoStash'].default,
  };
}

describe('RepoSettingsState', () => {
  test('starts at the schema defaults before any repo is set', () => {
    const transport = new FakeTransport();
    const bridge = new BridgeClient(transport);
    const state = new RepoSettingsState(bridge);
    expect(state.settings.value).toEqual(defaultSnapshot());
    state.dispose();
  });

  test('setRepoId loads the repo’s own stored settings', async () => {
    const transport = new FakeTransport();
    const bridge = new BridgeClient(transport);
    const state = new RepoSettingsState(bridge);

    transport.onRequest = (method, params) => {
      expect(method).toBe('repoSettings.get');
      expect(params).toEqual({ repoId: '/repos/a' });
      return { ...defaultSnapshot(), 'kiraSpace.pull.strategy': 'rebase' };
    };
    state.setRepoId('/repos/a');
    await sleep();

    expect(state.settings.value['kiraSpace.pull.strategy']).toBe('rebase');
    state.dispose();
  });

  test('setRepoId(undefined) resets to the schema defaults', async () => {
    const transport = new FakeTransport();
    const bridge = new BridgeClient(transport);
    const state = new RepoSettingsState(bridge);
    transport.onRequest = () => ({ ...defaultSnapshot(), 'kiraSpace.pull.strategy': 'merge' });
    state.setRepoId('/repos/a');
    await sleep();
    expect(state.settings.value['kiraSpace.pull.strategy']).toBe('merge');

    state.setRepoId(undefined);
    expect(state.settings.value).toEqual(defaultSnapshot());
    state.dispose();
  });

  test('set() patches only the changed leaf and adopts the server’s own resulting snapshot', async () => {
    const transport = new FakeTransport();
    const bridge = new BridgeClient(transport);
    const state = new RepoSettingsState(bridge);
    transport.onRequest = () => defaultSnapshot();
    state.setRepoId('/repos/a');
    await sleep();

    transport.onRequest = (method, params) => {
      expect(method).toBe('repoSettings.set');
      expect(params).toEqual({
        repoId: '/repos/a',
        patch: { 'kiraSpace.graph.pageSize': 1000 },
      });
      return { ...defaultSnapshot(), 'kiraSpace.graph.pageSize': 1000 };
    };
    await state.set({ 'kiraSpace.graph.pageSize': 1000 });
    expect(state.settings.value['kiraSpace.graph.pageSize']).toBe(1000);
    state.dispose();
  });

  // Settings round trip: default true, set false, adopt the server's snapshot (patch, don't replace), applied to the
  // eighth key.
  test('gitHost.provider round-trips: default auto, set off, adopts the result', async () => {
    const transport = new FakeTransport();
    const bridge = new BridgeClient(transport);
    const state = new RepoSettingsState(bridge);
    expect(state.settings.value['kiraSpace.gitHost.provider']).toBe('auto');

    transport.onRequest = () => defaultSnapshot();
    state.setRepoId('/repos/a');
    await sleep();
    expect(state.settings.value['kiraSpace.gitHost.provider']).toBe('auto');

    transport.onRequest = (method, params) => {
      expect(method).toBe('repoSettings.set');
      expect(params).toEqual({
        repoId: '/repos/a',
        patch: { 'kiraSpace.gitHost.provider': 'off' },
      });
      return { ...defaultSnapshot(), 'kiraSpace.gitHost.provider': 'off' };
    };
    await state.set({ 'kiraSpace.gitHost.provider': 'off' });
    expect(state.settings.value['kiraSpace.gitHost.provider']).toBe('off');
    state.dispose();
  });

  test('repoSettings.changed from a different repo is ignored entirely', async () => {
    const transport = new FakeTransport();
    const bridge = new BridgeClient(transport);
    const state = new RepoSettingsState(bridge);
    transport.onRequest = () => ({
      ...defaultSnapshot(),
      'kiraSpace.pull.strategy': 'rebase',
    });
    state.setRepoId('/repos/a');
    await sleep();
    expect(state.settings.value['kiraSpace.pull.strategy']).toBe('rebase');

    transport.emit('repoSettings.changed', {
      repoId: '/repos/b',
      settings: {
        ...defaultSnapshot(),
        'kiraSpace.pull.strategy': 'merge',
      },
    });

    expect(state.settings.value['kiraSpace.pull.strategy']).toBe('rebase');
    state.dispose();
  });

  test('repoSettings.changed from THIS repo replaces the whole snapshot', async () => {
    const transport = new FakeTransport();
    const bridge = new BridgeClient(transport);
    const state = new RepoSettingsState(bridge);
    transport.onRequest = () => defaultSnapshot();
    state.setRepoId('/repos/a');
    await sleep();

    transport.emit('repoSettings.changed', {
      repoId: '/repos/a',
      settings: { ...defaultSnapshot(), 'kiraSpace.graph.scope': 'head' },
    });

    expect(state.settings.value['kiraSpace.graph.scope']).toBe('head');
    state.dispose();
  });
});
