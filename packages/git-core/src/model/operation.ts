/**
 * The in-progress operation shape (classified server-side in Go) and the `OpRequest`/`OpResult`
 * union. Pure data and pure functions only.
 */

/** `HeadState` is already `core`'s own (`model/repo.ts`) — not re-declared here. */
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
  /** MERGE_HEAD / CHERRY_PICK_HEAD / REVERT_HEAD's content, or rebase's `onto`. */
  readonly otherSha: string | undefined;
  /** rebase only: `rebase-merge/head-name`'s content, e.g. `refs/heads/side`. */
  readonly headName: string | undefined;
  readonly conflictedPaths: readonly string[];
  /** True only where `git <op> --continue` exists — false only for bisect and
   *  unmergedOnly. Kept independent of `unmergedCount`: the
   *  *enablement* is
   *  `canContinue && unmergedCount === 0`, which is what lets a UI say "resolve the
   *  remaining N files, then Continue" rather than hiding the button outright. */
  readonly canContinue: boolean;
  readonly canAbort: boolean;
  /** `.git/sequencer/` present: a multi-commit revert or cherry-pick mid-run, where `--abort`
   *  is what delivers §7.10's all-or-nothing. */
  readonly isSequence: boolean;
  /** Continue is *enabled* only when this is 0 (§7.11). Kept separate from
   *  `conflictedPaths.length` so a host that caps the path list cannot accidentally enable it. */
  readonly unmergedCount: number;
  /** True for `cherryPick` and `revert` — the two sequencer operations git gives a
   *  `--skip` — and `rebase` too. Without this the banner would offer a Continue
   *  that cannot succeed on an empty pick (`CHERRY_PICK_HEAD` present, zero unmerged paths —
   *  Continue refuses, `--skip` is git's own named remedy). */
  readonly canSkip: boolean;
}

// ---------------------------------------------------------------------------------------
// The op.run union, and the undo slot's own wire-shaped snapshot (structurally copied onto
// the wire by packages/ipc — see that package's contract.ts).
// ---------------------------------------------------------------------------------------

export type OpRequest =
  | {
      readonly kind: 'checkout';
      readonly target: string;
      readonly mode: 'switch' | 'detach';
      /** §7.5's "discard" route: `git switch --discard-changes`. Cannot clear an untracked
       *  block (probe P9) — the UI never offers it for one. */
      readonly discardLocalChanges: boolean;
      /** G28 D3: prepend a whole-tree `stash push [-u]` tagged with the CURRENT branch, so the
       *  switch cannot be blocked by a dirty tree. Never popped back (D1). Mutually exclusive
       *  with `discardLocalChanges`. */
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
      /** Present ⇒ annotated (`-a -m`). Absent ⇒ lightweight. On `force`, an annotated tag
       *  MUST re-supply this or `-f` downgrades it to lightweight (probe P3). */
      readonly message: string | undefined;
      readonly force: boolean;
    }
  | { readonly kind: 'tagDelete'; readonly name: string }
  | { readonly kind: 'tagPush'; readonly remote: string; readonly names: readonly string[] | 'all' }
  | { readonly kind: 'tagDeleteRemote'; readonly remote: string; readonly name: string }
  | {
      readonly kind: 'stashPush';
      /** Undefined → git's own `WIP on <branch>: …`. */
      readonly message: string | undefined;
      readonly includeUntracked: boolean;
      readonly keepIndex: boolean;
      /** Joined after a literal `--`. Empty ⇒ the whole worktree. */
      readonly paths: readonly string[];
    }
  /** `apply` accepts a raw sha, so this addresses by sha and needs no index guard (probe 8). */
  | { readonly kind: 'stashApply'; readonly sha: string; readonly restoreIndex: boolean }
  /** `pop` REFUSES a raw sha, so the argv must use `stash@{index}` and the service verifies
   *  `rev-parse stash@{index} === sha` immediately before writing (probe 8). */
  | {
      readonly kind: 'stashPop';
      readonly sha: string;
      readonly index: number;
      readonly restoreIndex: boolean;
    }
  | { readonly kind: 'stashDrop'; readonly sha: string; readonly index: number }
  /** Addressed by `stash@{index}`: given a raw sha, `stash branch` applies but silently never
   *  drops (probe 8). G28 D12: `scope: 'global'` skips the stack-position verification entirely. */
  | {
      readonly kind: 'stashBranch';
      readonly branch: string;
      readonly sha: string;
      readonly index: number;
      readonly scope?: 'stack' | 'global';
    }
  /** G25 D2/D3: three explicit creation modes, always with an explicit commit-ish — bare DWIM
   *  (probe M8) is never relied on. Deliberately no `force` (G28 owns the "already checked out
   *  elsewhere" auto-detach answer). */
  | {
      readonly kind: 'worktreeAdd';
      readonly path: string;
      readonly mode: 'existingBranch' | 'newBranch' | 'detach';
      readonly branch: string | undefined;
      readonly startPoint: string | undefined;
    }
  /** G25 D2/D8: `force`/`confirmToken` are both re-derived and re-checked host-side immediately
   *  before the write, never trusted as the client's own claim. */
  | {
      readonly kind: 'worktreeRemove';
      readonly path: string;
      readonly force: boolean;
      readonly confirmToken: string | undefined;
    }
  /** G28 D10: saves an entry into the global stash bucket — ALWAYS COPIES, never drops its
   *  source. `sha: undefined` snapshots the current working tree; otherwise the sha of an
   *  existing stash-stack or global entry to promote. */
  | { readonly kind: 'globalStashSave'; readonly label: string; readonly sha: string | undefined }
  /** G28 D11: removes one entry from the global bucket. */
  | { readonly kind: 'globalStashRemove'; readonly sha: string };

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
  /** P8: `git`'s own `(stale info)` — the bare `--force-with-lease` lease was violated because
   *  the remote moved and we never fetched it. Probe 1, rows 1-2. */
  | 'LeaseViolation'
  /** P8: `git`'s own `(remote ref updated since checkout)` — `--force-if-includes` caught a
   *  remote move we DID fetch but have not integrated. Probe 1, row 3. Kept distinct from
   *  `LeaseViolation`: the remedies differ (fetch-and-look vs. you-already-saw-this). */
  | 'RemoteRefUpdated'
  /** P8: a transport-level failure (`Could not resolve host`, `Connection refused/timed out`) —
   *  never git's own decision, always the network. */
  | 'NetworkFailed'
  /** P8: the remote itself does not exist (`Repository not found`, "does not appear to be a
   *  git repository"). */
  | 'RemoteNotFound'
  /** P8: neither git says this nor could it — the confirmation token `remote.run` requires for
   *  a protected-branch force-push/delete was absent or did not match (D52). */
  | 'ProtectedBranch'
  /** P8: a remote op was cancelled mid-flight (D50) — never a git-reported failure either. */
  | 'Cancelled'
  /** A pop/apply merged with conflicts. Deliberately NOT detected from a stderr pattern — a
   *  conflicting pop writes to stdout and leaves stderr empty — `RepoService`
   *  classifies it from `exitCode !== 0` plus a post-op status read-back finding unmerged paths.
   *  The stash is ALWAYS kept; the message says so. */
  | 'StashConflict'
  /** P9: `apply --index`/`pop --index` onto an already-conflicted index —
   *  `error: conflicts in index. Try without --index.` (probe 10). Distinct from `StashConflict`
   *  because the remedy is different and git names it exactly: retry the same op with
   *  `restoreIndex: false`. */
  | 'StashIndexConflict'
  /** P9: untracked files in the way of restoring the stash's own untracked half — the ONE
   *  non-atomic failure in the phase: the tracked half was already applied and the stash was
   *  kept (probe 3). */
  | 'StashUntrackedCollision'
  /** The typed confirmation a destructive `worktreeRemove` requires was absent or did not match,
   *  re-checked host-side. */
  | 'ConfirmationRequired'
  /** G25 D15, probe M5: `fatal: cannot remove a locked working tree, lock reason: <reason>`.
   *  Kept distinct from `LockHeld` (another process holds index.lock — a different remedy). */
  | 'WorktreeLocked'
  /** G28 D10: `globalStashSave` from the current working tree with nothing dirty — `git stash
   *  create` answers exit 0 with empty output on a clean tree (probe P4). */
  | 'NothingToStash'
  /** `remote.run`'s pull integrate phase
   *  (merge/rebase) re-checks HEAD is still the branch the pull was started for, immediately
   *  before that write — a fetch can take arbitrary wall-clock time, during which another
   *  window/terminal can check out a different branch, and without this the merge/rebase would
   *  silently land on whatever is checked out now instead. */
  | 'BranchChanged'
  | 'Unknown';

export interface UndoSlotSnapshot {
  readonly id: string;
  /** "Deleted branch feature" — §7.12's "labelled with what it will undo". */
  readonly label: string;
  /** "was d657c6e" — §7.12's "captured recovery sha is shown alongside the button". */
  readonly recoverySha: string;
  readonly createdAt: number;
}

export interface OpResult {
  readonly ok: boolean;
  readonly error: { readonly kind: OpErrorKind; readonly message: string } | undefined;
  /** The slot AFTER this op: a new record for an undoable op, `null` for any other (which
   *  clears it — §7.12's "performing another operation clears the undo slot"). */
  readonly undo: UndoSlotSnapshot | null;
  /** Read back after the op, success or failure — the reconcile step. */
  readonly head: HeadState;
  readonly inProgress: InProgressOperation | null;
}

// ---------------------------------------------------------------------------------------
// The gate: "operations that git would refuse anyway" while an operation is in
// progress. git refuses switch during merge/cherry-pick/rebase/revert; it does NOT refuse
// branch/tag creation. So the gate is scoped to checkout plus stashPop/stashApply/stashBranch —
// `classifyStashPop` already emits an `inProgressOperation` blocker for these three, and
// GATED_OP_KINDS is what additionally makes the toolbar disable them. `stashPush`
// and `stashDrop` are deliberately NOT gated: stashing during a conflicted state is a
// legitimate escape hatch, and dropping touches only the stash stack, never the worktree.
// ---------------------------------------------------------------------------------------

const GATED_OP_KINDS: ReadonlySet<OpRequest['kind']> = new Set([
  'checkout',
  'stashPop',
  'stashApply',
  'stashBranch',
]);

/** Pure predicate over `(inProgress, opKind)` — no component may reimplement this as a chain of
 *  `v-if`s (W12's own "Done when"). */
export function canRunOp(
  inProgress: InProgressOperation | null,
  opKind: OpRequest['kind'],
): boolean {
  if (inProgress === null) return true;
  return !GATED_OP_KINDS.has(opKind);
}

/** The one sentence naming an in-progress operation in the user's terms — shared by the banner
 *  and every gated control's disabled tooltip, so the two can never disagree about the reason
 *  (§7.11: "disabled with the banner as the explanation"). */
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
