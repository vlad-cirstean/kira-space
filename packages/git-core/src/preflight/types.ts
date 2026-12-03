/**
 * The pre-flight result shapes — pure data, produced by `checkout.ts` / `tag.ts`'s classifiers and
 * rendered as-is by the dialogs.
 */
import type { TextRef } from '../lib/textRef.ts';
import type { InProgressOperation } from '../model/operation.ts';
import type { RefKind } from '../model/ref.ts';
import type { PullStrategy, PullStrategySource } from '../model/remote.ts';

/** One path from `status`, discriminated by whether it is tracked — the two halves that
 *  produce different blockers and different remedies. */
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
  /** True when the result is a detached HEAD: a tag, a raw sha, or an explicitly detached
   *  checkout of a remote-tracking ref. */
  readonly detaches: boolean;
  /** Set when the only way to land ON A BRANCH is to create one tracking a remote — the DWIM
   *  case (probe P7), surfaced as an explicit choice instead of happening silently. */
  readonly createsTracking: { readonly branch: string; readonly upstream: string } | undefined;
  /** D \ T: the local changes that will survive the switch. Empty on a clean tree. */
  readonly carried: readonly string[];
  /**
   * Ordered: `inProgressOperation` (makes every other remedy moot), `worktreeConflict`, `blockedByUntracked`,
   * `blockedByTracked`; the dialog renders the first blocker as headline and the rest as detail.
   */
  readonly blockers: readonly CheckoutBlocker[];
  /** "clean" = nothing local at all. "cleanCarry" = the carry case; still no prompt, but the
   *  confirmation copy differs and the UI announces what carried. */
  readonly verdict: 'clean' | 'cleanCarry' | 'blocked';
  /**
   * Routes the UI may offer for a `blockedByTracked` verdict: `["discard"]` (`[]` when an untracked block is also present,
   * since discard cannot clear it), plus `"stashAndCarry"`; `"autoStash"` (whole-tree `stash push [-u]` tagged with the CURRENT
   * branch, never popped back) whenever either dirty-blocker kind is present; `"detachHere"` whenever a `worktreeConflict`
   * blocker is present for a `switch`-mode request to a branch or remote-branch target. The last two compose when both blocker kinds occur.
   */
  readonly routes: readonly ('discard' | 'stashAndCarry' | 'autoStash' | 'detachHere')[];
}

// P8 — pull and push pre-flight. Also the two the wire carries.

/**
 * The autostash seam: empty, like `CheckoutPreflight.routes`; `buildPullPreflight` offers it whenever `blockers` is
 * non-empty, since `dirtyNonFastForward` is the only `PullBlocker`.
 */
export type PullRoute = 'stashAndCarry';

export type PullBlocker = 'dirtyNonFastForward';

export interface PullPreflight {
  readonly strategy: PullStrategy;
  readonly source: PullStrategySource;
  /**
   * `true` only when `strategy` is `rebase`, `source` is `branchConfig` or `pullConfig`, and the winning key holds `merges` or
   * `m`; `false` otherwise, including every `explicit`, `setting` and `default` source.
   */
  readonly rebaseMerges: boolean;
  readonly upstream: string | null;
  readonly ahead: number;
  readonly behind: number;
  readonly dirty: boolean;
  /** Empty through P8. P9's `buildPullPreflight` populates `["stashAndCarry"]` exactly when
   *  `blockers` is non-empty — see `PullRoute`'s own doc comment. */
  readonly routes: readonly PullRoute[];
  readonly blockers: readonly PullBlocker[];
}

export interface PushPreflight {
  readonly upstream: string | null;
  readonly wouldSetUpstream: boolean;
  readonly ahead: number;
  readonly behind: number;
  /**
   * The remote-tracking sha the lease is checked against, read here and shown in the dialog so "you are about to overwrite
   * <sha>" is a fact. `null` when the ref does not exist yet.
   */
  readonly remoteTip: string | null;
  /** The matched protected pattern, or `null` — never a bare boolean (reasoning,
   *  `matchProtectedBranch`'s doc comment). */
  readonly protectedBy: string | null;
  readonly fastForward: boolean;
  /**
   * The branch a force-push lands on: the resolved UPSTREAM remote branch name, which can differ from the LOCAL name a stacked
   * or renamed branch tracks (mirrors the Go type in `apps/kira-space`).
   */
  readonly resolvedBranch: string;
}

/**
 * Never wire-carried (see the file header). `existing` and `existingIsAnnotated` let the dialog phrase the "move it"
 * confirmation and, for an annotated tag, refuse to proceed without a re-supplied message (`git tag -f <name> <sha>` silently downgrades it).
 */
export interface TagCreatePreflight {
  readonly nameValid: boolean;
  readonly nameError: TextRef | undefined;
  readonly exists: boolean;
  readonly existingIsAnnotated: boolean;
  readonly requiresAnnotationToPreserve: boolean;
  readonly verdict: 'clean' | 'invalidName' | 'blockedByExisting' | 'movesWithForce';
}

// P9 — stash branch pre-flight, wire-carried.

/**
 * `stash branch <name> <sha>` gets no pop prediction (checking out the stash's base and applying it there is clean by
 * construction), but it is non-atomic on failure with no auto-rollback, so it nests a `checkout` pre-flight: the
 * branch-creation half can be blocked like any checkout.
 */
export interface StashBranchPreflight {
  readonly name: {
    readonly valid: boolean;
    readonly error: string | undefined;
    readonly exists: boolean;
  };
  readonly checkout: CheckoutPreflight;
  readonly verdict: 'clean' | 'invalidName' | 'blocked';
}
