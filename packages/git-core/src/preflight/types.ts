/** Pre-flight result shapes: pure data from the classifiers, rendered as is by the dialogs. */
import type { TextRef } from '../lib/textRef.ts';
import type { InProgressOperation } from '../model/operation.ts';
import type { RefKind } from '../model/ref.ts';
import type { PullStrategy, PullStrategySource } from '../model/remote.ts';

/** One path from `status`, split by tracked or not: each half has its own blockers and remedies. */
export interface DirtyPath {
  readonly path: string;
  readonly tracked: boolean;
}

export type CheckoutBlocker =
  | { readonly kind: 'blockedByTracked'; readonly paths: readonly string[] }
  | { readonly kind: 'blockedByUntracked'; readonly paths: readonly string[] }
  | { readonly kind: 'inProgressOperation'; readonly operation: InProgressOperation }
  | { readonly kind: 'worktreeConflict'; readonly branch: string; readonly worktreePath: string };

export interface CheckoutPreflight {
  readonly target: { readonly kind: RefKind | 'sha'; readonly name: string };
  /** True for a detached HEAD: a tag, a raw sha, or a detached remote-tracking checkout. */
  readonly detaches: boolean;
  /** Set when landing on a branch means creating one that tracks a remote: an explicit choice. */
  readonly createsTracking: { readonly branch: string; readonly upstream: string } | undefined;
  /** D \ T: the local changes that survive the switch; empty on a clean tree. */
  readonly carried: readonly string[];
  /** Ordered: in-progress operation, worktree conflict, untracked block, tracked block. */
  readonly blockers: readonly CheckoutBlocker[];
  /** "cleanCarry" is the carry case: no prompt, but the confirmation copy names what carried. */
  readonly verdict: 'clean' | 'cleanCarry' | 'blocked';
  /**
   * Routes the UI may offer: `discard` (not with an untracked block), `stashAndCarry`, `autoStash`
   * (never popped) for a dirty blocker, `detachHere` for a worktree conflict.
   */
  readonly routes: readonly ('discard' | 'stashAndCarry' | 'autoStash' | 'detachHere')[];
}

/** The autostash seam: `buildPullPreflight` offers it whenever `blockers` is non-empty. */
export type PullRoute = 'stashAndCarry';

export type PullBlocker = 'dirtyNonFastForward';

export interface PullPreflight {
  readonly strategy: PullStrategy;
  readonly source: PullStrategySource;
  /**
   * True only for a `rebase` strategy from branch or pull config whose key holds `merges` or `m`.
   */
  readonly rebaseMerges: boolean;
  readonly upstream: string | null;
  readonly ahead: number;
  readonly behind: number;
  readonly dirty: boolean;
  /** `["stashAndCarry"]` exactly when `blockers` is non-empty, see `PullRoute`. */
  readonly routes: readonly PullRoute[];
  readonly blockers: readonly PullBlocker[];
}

export interface PushPreflight {
  readonly upstream: string | null;
  readonly wouldSetUpstream: boolean;
  readonly ahead: number;
  readonly behind: number;
  /** The remote-tracking sha the lease checks, shown in the dialog; `null` for a new ref. */
  readonly remoteTip: string | null;
  /** The matched protected pattern, or `null`, never a bare boolean. */
  readonly protectedBy: string | null;
  readonly fastForward: boolean;
  /** The upstream branch a force-push lands on; a stacked or renamed branch can differ locally. */
  readonly resolvedBranch: string;
}

/** Never wire-carried. `existing` and `existingIsAnnotated` gate the "move it" confirmation. */
export interface TagCreatePreflight {
  readonly nameValid: boolean;
  readonly nameError: TextRef | undefined;
  readonly exists: boolean;
  readonly existingIsAnnotated: boolean;
  readonly requiresAnnotationToPreserve: boolean;
  readonly verdict: 'clean' | 'invalidName' | 'blockedByExisting' | 'movesWithForce';
}

/** `stash branch` has no pop prediction but fails non-atomically, so it nests a checkout one. */
export interface StashBranchPreflight {
  readonly name: {
    readonly valid: boolean;
    readonly error: string | undefined;
    readonly exists: boolean;
  };
  readonly checkout: CheckoutPreflight;
  readonly verdict: 'clean' | 'invalidName' | 'blocked';
}
