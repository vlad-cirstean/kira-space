import { describe, expect, test } from 'bun:test';
import { canRunOp, describeInProgress, type InProgressOperation } from './operation.ts';

describe('canRunOp — the gate (§7.11)', () => {
  test('nothing in progress: every op kind is allowed', () => {
    expect(canRunOp(null, 'checkout')).toBe(true);
    expect(canRunOp(null, 'branchCreate')).toBe(true);
    expect(canRunOp(null, 'tagDelete')).toBe(true);
  });

  const inProgress: InProgressOperation = {
    kind: 'merge',
    otherSha: 'sha',
    headName: undefined,
    conflictedPaths: ['a'],
    canContinue: true,
    canAbort: true,
    isSequence: false,
    unmergedCount: 1,
    canSkip: false,
  };

  test('in progress: checkout is gated', () => {
    expect(canRunOp(inProgress, 'checkout')).toBe(false);
  });

  test('in progress: branch/tag creation and deletion are NOT gated (git allows them)', () => {
    expect(canRunOp(inProgress, 'branchCreate')).toBe(true);
    expect(canRunOp(inProgress, 'branchDelete')).toBe(true);
    expect(canRunOp(inProgress, 'branchRename')).toBe(true);
    expect(canRunOp(inProgress, 'tagCreate')).toBe(true);
    expect(canRunOp(inProgress, 'tagDelete')).toBe(true);
    expect(canRunOp(inProgress, 'tagPush')).toBe(true);
    expect(canRunOp(inProgress, 'tagDeleteRemote')).toBe(true);
  });
});

describe('describeInProgress', () => {
  function op(
    partial: Partial<InProgressOperation> & Pick<InProgressOperation, 'kind'>,
  ): InProgressOperation {
    return {
      otherSha: undefined,
      headName: undefined,
      conflictedPaths: [],
      canContinue: false,
      canAbort: true,
      isSequence: false,
      unmergedCount: 0,
      canSkip: false,
      ...partial,
    };
  }

  test('merge: key with the shortened sha', () => {
    expect(describeInProgress(op({ kind: 'merge', otherSha: '0123456789abcdef' }))).toEqual({
      key: 'git.op.inProgress.merge.withSha.label',
      params: { sha: '0123456' },
    });
  });

  test('cherryPick: key with the shortened sha', () => {
    expect(describeInProgress(op({ kind: 'cherryPick', otherSha: 'fedcba9876543210' }))).toEqual({
      key: 'git.op.inProgress.cherryPick.withSha.label',
      params: { sha: 'fedcba9' },
    });
  });

  test('revert: key with the shortened sha', () => {
    expect(describeInProgress(op({ kind: 'revert', otherSha: 'aaaaaaaaaaaa' }))).toEqual({
      key: 'git.op.inProgress.revert.withSha.label',
      params: { sha: 'aaaaaaa' },
    });
  });

  test('bisect: plain key, no sha to show', () => {
    expect(describeInProgress(op({ kind: 'bisect' }))).toEqual({
      key: 'git.op.inProgress.bisect.label',
    });
  });

  test('rebase: strips the refs/heads/ prefix from headName', () => {
    expect(
      describeInProgress(op({ kind: 'rebase', headName: 'refs/heads/feature', otherSha: 'sha' })),
    ).toEqual({ key: 'git.op.inProgress.rebase.withBranch.label', params: { branch: 'feature' } });
  });

  test('rebase: plain key when headName is undefined', () => {
    expect(describeInProgress(op({ kind: 'rebase', headName: undefined }))).toEqual({
      key: 'git.op.inProgress.rebase.label',
    });
  });

  test('unmergedOnly: fixed key, ignores any otherSha', () => {
    expect(describeInProgress(op({ kind: 'unmergedOnly' }))).toEqual({
      key: 'git.op.inProgress.unmergedOnly.label',
    });
  });

  test('a kind with no otherSha takes the plain key', () => {
    expect(describeInProgress(op({ kind: 'merge', otherSha: undefined }))).toEqual({
      key: 'git.op.inProgress.merge.label',
    });
  });
});
