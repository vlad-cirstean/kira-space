/**
 * The in-progress operation shape (classified in Go) and the `OpRequest`/`OpResult` union: pure
 * data and functions.
 */

import { shortSha } from '../lib/sha.ts';
import type { TextRef } from '../lib/textRef.ts';
import type { HeadState } from './repo.ts';

export type InProgressKind =
  | 'merge'
  | 'cherryPick'
  | 'revert'
  | 'rebase'
  | 'bisect'
  | 'unmergedOnly';

export interface InProgressOperation {
  readonly kind: InProgressKind;
  /** MERGE_HEAD, CHERRY_PICK_HEAD or REVERT_HEAD content, or rebase's `onto`. */
  readonly otherSha: string | undefined;
  /** rebase only: `rebase-merge/head-name`'s content, e.g. `refs/heads/side`. */
  readonly headName: string | undefined;
  readonly conflictedPaths: readonly string[];
  /**
   * True only where `git <op> --continue` exists; enablement is `canContinue && unmergedCount ===
   * 0`, so the UI can say "resolve N files, then Continue".
   */
  readonly canContinue: boolean;
  readonly canAbort: boolean;
  /**
   * `.git/sequencer/` present: a multi-commit revert or cherry-pick mid-run, where `--abort` is
   * all-or-nothing.
   */
  readonly isSequence: boolean;
  /**
   * Continue is enabled only at 0; separate from `conflictedPaths.length` so a capped path list
   * cannot enable it.
   */
  readonly unmergedCount: number;
  /**
   * True where git gives a `--skip` (cherryPick, revert, rebase); Continue cannot succeed on an
   * empty pick.
   */
  readonly canSkip: boolean;
}

// The op.run union, structurally copied onto the wire by packages/ipc.

export type OpRequest =
  | {
      readonly kind: 'checkout';
      readonly target: string;
      readonly mode: 'switch' | 'detach';
      /**
       * The "discard" route, `git switch --discard-changes`; it cannot clear an untracked block, so
       * the UI never offers it for one.
       */
      readonly discardLocalChanges: boolean;
      /**
       * Prepend a whole-tree `stash push [-u]` tagged with the current branch so a dirty tree
       * cannot block the switch; never popped. Exclusive with `discardLocalChanges`.
       */
      readonly autoStash: boolean;
    }
  | {
      readonly kind: 'branchCreate';
      readonly name: string;
      readonly startPoint: string;
      readonly checkout: boolean;
      readonly track: string | undefined;
    }
  | { readonly kind: 'branchDelete'; readonly name: string; readonly force: boolean }
  | { readonly kind: 'branchRename'; readonly from: string; readonly to: string }
  | {
      readonly kind: 'tagCreate';
      readonly name: string;
      readonly target: string;
      /**
       * Present means annotated (`-a -m`), absent lightweight; on `force` an annotated tag must
       * re-supply it or `-f` downgrades it.
       */
      readonly message: string | undefined;
      readonly force: boolean;
    }
  | { readonly kind: 'tagDelete'; readonly name: string }
  | { readonly kind: 'tagPush'; readonly remote: string; readonly names: readonly string[] | 'all' }
  | { readonly kind: 'tagDeleteRemote'; readonly remote: string; readonly name: string }
  | {
      readonly kind: 'stashPush';
      /** Undefined means git's own `WIP on <branch>`. */
      readonly message: string | undefined;
      readonly includeUntracked: boolean;
      readonly keepIndex: boolean;
      /** Joined after a literal `--`; empty means the whole worktree. */
      readonly paths: readonly string[];
    }
  /** `apply` accepts a raw sha, so no index guard is needed. */
  | { readonly kind: 'stashApply'; readonly sha: string; readonly restoreIndex: boolean }
  /**
   * `pop` refuses a raw sha: argv uses `stash@{index}` and the service checks `rev-parse
   * stash@{index} === sha` before writing.
   */
  | {
      readonly kind: 'stashPop';
      readonly sha: string;
      readonly index: number;
      readonly restoreIndex: boolean;
    }
  | { readonly kind: 'stashDrop'; readonly sha: string; readonly index: number }
  /** Addressed by `stash@{index}`: given a raw sha, `stash branch` applies but never drops. */
  | {
      readonly kind: 'stashBranch';
      readonly branch: string;
      readonly sha: string;
      readonly index: number;
    }
  /**
   * Three explicit creation modes, always with a commit-ish; no `force`, since the
   * checked-out-elsewhere auto-detach is owned elsewhere.
   */
  | {
      readonly kind: 'worktreeAdd';
      readonly path: string;
      readonly mode: 'existingBranch' | 'newBranch' | 'detach';
      readonly branch: string | undefined;
      readonly startPoint: string | undefined;
    }
  /**
   * `force` and `confirmToken` are re-derived and re-checked host-side before the write, never
   * trusted from the client.
   */
  | {
      readonly kind: 'worktreeRemove';
      readonly path: string;
      readonly force: boolean;
      readonly confirmToken: string | undefined;
    };

export type OpErrorKind =
  | 'AuthFailed'
  | 'NonFastForward'
  | 'Conflict'
  | 'DirtyWorktree'
  | 'UntrackedWouldBeOverwritten'
  | 'LockHeld'
  | 'NotFound'
  | 'AlreadyExists'
  | 'NotFullyMerged'
  | 'WorktreeConflict'
  | 'OperationInProgress'
  | 'RemoteRefMissing'
  | 'HookRejected'
  /**
   * git's `(stale info)`: the bare `--force-with-lease` lease was violated because the remote moved
   * unfetched.
   */
  | 'LeaseViolation'
  /**
   * git's `(remote ref updated since checkout)`: `--force-if-includes` caught a fetched but
   * unintegrated move; the remedy differs from `LeaseViolation`.
   */
  | 'RemoteRefUpdated'
  /**
   * Transport failure (`Could not resolve host`, `Connection refused/timed out`): the network,
   * never git.
   */
  | 'NetworkFailed'
  /** The remote does not exist (`Repository not found`). */
  | 'RemoteNotFound'
  /**
   * The `remote.run` confirmation token for a protected-branch force-push or delete was absent or
   * wrong.
   */
  | 'ProtectedBranch'
  /** A remote op was cancelled mid-flight. */
  | 'Cancelled'
  /**
   * A pop or apply merged with conflicts, found from `exitCode !== 0` plus unmerged paths (stderr
   * stays empty); the stash is kept.
   */
  | 'StashConflict'
  /** `--index` onto an already-conflicted index; retry with `restoreIndex: false`. */
  | 'StashIndexConflict'
  /**
   * Untracked files block restoring the stash's untracked half: the one non-atomic failure, the
   * tracked half is applied and the stash kept.
   */
  | 'StashUntrackedCollision'
  /**
   * The typed confirmation for a destructive `worktreeRemove` was absent or wrong, re-checked
   * host-side.
   */
  | 'ConfirmationRequired'
  /**
   * `fatal: cannot remove a locked working tree`; distinct from `LockHeld` (index.lock), a
   * different remedy.
   */
  | 'WorktreeLocked'
  /**
   * The pull integrate phase re-checks HEAD is still the pull's branch before writing: a long fetch
   * may let another window check out another branch.
   */
  | 'BranchChanged'
  | 'Unknown';

export interface OpResult {
  readonly ok: boolean;
  readonly error: { readonly kind: OpErrorKind; readonly message: string } | undefined;
  /** Read back after the op, success or failure, to reconcile. */
  readonly head: HeadState;
  readonly inProgress: InProgressOperation | null;
}

// `stashPush` and `stashDrop` are not gated: stashing mid-conflict is a legitimate escape hatch and
// a drop never touches the worktree.

const GATED_OP_KINDS: ReadonlySet<OpRequest['kind']> = new Set([
  'checkout',
  'stashPop',
  'stashApply',
  'stashBranch',
]);

/** Pure predicate over `(inProgress, opKind)`; no component reimplements it as `v-if`s. */
export function canRunOp(
  inProgress: InProgressOperation | null,
  opKind: OpRequest['kind'],
): boolean {
  if (inProgress === null) return true;
  return !GATED_OP_KINDS.has(opKind);
}

/**
 * The one sentence naming an in-progress operation, shared by the banner and every gated control's
 * tooltip so they cannot disagree.
 */
export function describeInProgress(op: InProgressOperation): TextRef {
  switch (op.kind) {
    case 'rebase': {
      const branch = op.headName?.replace(/^refs\/heads\//, '');
      return branch
        ? { key: 'git.op.inProgress.rebase.withBranch.label', params: { branch } }
        : { key: 'git.op.inProgress.rebase.label' };
    }
    case 'unmergedOnly':
      return { key: 'git.op.inProgress.unmergedOnly.label' };
    case 'bisect':
      return { key: 'git.op.inProgress.bisect.label' };
    case 'merge':
      return op.otherSha
        ? { key: 'git.op.inProgress.merge.withSha.label', params: { sha: shortSha(op.otherSha) } }
        : { key: 'git.op.inProgress.merge.label' };
    case 'cherryPick':
      return op.otherSha
        ? {
            key: 'git.op.inProgress.cherryPick.withSha.label',
            params: { sha: shortSha(op.otherSha) },
          }
        : { key: 'git.op.inProgress.cherryPick.label' };
    case 'revert':
      return op.otherSha
        ? { key: 'git.op.inProgress.revert.withSha.label', params: { sha: shortSha(op.otherSha) } }
        : { key: 'git.op.inProgress.revert.label' };
  }
}
