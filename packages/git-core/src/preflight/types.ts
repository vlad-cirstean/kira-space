/**
 * The pre-flight result shapes — pure data, produced by `checkout.ts` / `tag.ts`'s
 * classifiers and rendered as-is by the dialogs. `CheckoutPreflight` is
 * also carried by the wire (`packages/ipc`'s structural copies); `TagCreatePreflight` never
 * crosses the wire — tag-name validation is cheap enough, and needs nothing but the already-
 * loaded ref list, to run client-side (`ui/src/state/ops.ts` imports `classifyTagCreate`
 * directly).
 */
import type { TextRef } from '../lib/textRef.ts';
import type { InProgressOperation, ResetMode } from '../model/operation.ts';
import type { RefKind } from '../model/ref.ts';
import type { PullStrategy, PullStrategySource } from '../model/remote.ts';

/** One path from `status`, discriminated by whether it is tracked — the two halves §7.5 says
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
   *  checkout of a remote-tracking ref. §7.9: checking out a tag "says plainly that it results
   *  in a detached HEAD". */
  readonly detaches: boolean;
  /** Set when the only way to land ON A BRANCH is to create one tracking a remote — the DWIM
   *  case (probe P7), surfaced as an explicit choice instead of happening silently. */
  readonly createsTracking: { readonly branch: string; readonly upstream: string } | undefined;
  /** D \ T: the local changes that will survive the switch. Empty on a clean tree. */
  readonly carried: readonly string[];
  /** Ordered: `inProgressOperation` first (it makes every other remedy moot), then
   *  `worktreeConflict`, then `blockedByUntracked`, then `blockedByTracked` — the dialog renders
   *  the first blocker as its headline and the rest as detail. */
  readonly blockers: readonly CheckoutBlocker[];
  /** "clean" = nothing local at all. "cleanCarry" = §7.5's carry case; still no prompt, but the
   *  confirmation copy differs and the UI announces what carried. */
  readonly verdict: 'clean' | 'cleanCarry' | 'blocked';
  /** Which routes the UI may offer for a `blockedByTracked` verdict. Emits `["discard"]` (or
   *  `[]` when an untracked block is also present — discard cannot clear that). Adds
   *  `"stashAndCarry"` here rather than in the component. Adds two more:
   *  `"autoStash"` (whole-tree `stash push [-u]`, tagged with the CURRENT branch, never popped
   *  back — offered whenever EITHER dirty-blocker kind is present, unlike the two routes above,
   *  which the untracked case suppresses) and `"detachHere"` (offered whenever a
   *  `worktreeConflict` blocker is present for a `switch`-mode request to a branch/remote-branch
   *  target — composes freely with `"autoStash"` when both blocker kinds are present at once). */
  readonly routes: readonly ('discard' | 'stashAndCarry' | 'autoStash' | 'detachHere')[];
}

/** One `merge-tree` outcome; `RevertPrediction` is its alias. */
export type MergeOutcomePrediction =
  | { readonly kind: 'clean' }
  | { readonly kind: 'conflicts'; readonly paths: readonly string[] }
  | { readonly kind: 'unknown'; readonly reason: string };
export type RevertPrediction = MergeOutcomePrediction;

// ---------------------------------------------------------------------------------------
// P8 — pull and push pre-flight (§7.3/§7.4). Also the two the wire carries.
// ---------------------------------------------------------------------------------------

/** The autostash seam — empty (mirrors `CheckoutPreflight.routes`'s own precedent exactly); the
 *  `buildPullPreflight` offers it whenever `blockers` is non-empty, since `dirtyNonFastForward`
 *  is the only `PullBlocker` there is. */
export type PullRoute = 'stashAndCarry';

export type PullBlocker = 'dirtyNonFastForward';

export interface PullPreflight {
  readonly strategy: PullStrategy;
  readonly source: PullStrategySource;
  /** `true` only when `strategy` is `rebase`, `source` is `branchConfig` or `pullConfig`, and the
   *  key that won the ladder holds `merges`/`m`. `false` otherwise, including every
   *  `explicit`/`setting`/`default` source. */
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
  /** The remote-tracking sha the lease will be checked against — read here and shown in the
   *  dialog, so "you are about to overwrite <sha>" is a fact, not a guess. `null` when the
   *  remote-tracking ref does not exist yet (nothing to overwrite). */
  readonly remoteTip: string | null;
  /** The matched protected pattern, or `null` — never a bare boolean (D52's own reasoning,
   *  `matchProtectedBranch`'s doc comment). */
  readonly protectedBy: string | null;
  readonly fastForward: boolean;
  /** The branch a force-push actually lands on: the resolved UPSTREAM remote branch name, which
   *  can differ from the LOCAL branch name a stacked/renamed branch tracks (F2, P108 Part 16
   *  review, `apps/kira-space`'s own Go mirror of this type). */
  readonly resolvedBranch: string;
}

/** Never wire-carried — see the file header. `existing`/`existingIsAnnotated` are what let the
 *  dialog phrase the "move it" confirmation and, for an annotated tag, refuse to proceed without
 *  a re-supplied message (probe P3: `git tag -f <name> <sha>` silently downgrades it). */
export interface TagCreatePreflight {
  readonly nameValid: boolean;
  readonly nameError: TextRef | undefined;
  readonly exists: boolean;
  readonly existingIsAnnotated: boolean;
  readonly requiresAnnotationToPreserve: boolean;
  readonly verdict: 'clean' | 'invalidName' | 'blockedByExisting' | 'movesWithForce';
}

// ---------------------------------------------------------------------------------------
// P9 — stash pop / stash branch pre-flight (§7.6). Both are wire-carried.
// ---------------------------------------------------------------------------------------

/** §7.6's two pre-flight blockers, same D∩T pattern as `CheckoutBlocker` — `untrackedCollision`
 *  is non-atomic (probe 4: git restores the untracked files it *can*, then fails), while
 *  `localChangesWouldBeOverwritten` is atomic (probe 5: git refuses before touching anything). */
export type StashPopBlocker =
  | { readonly kind: 'untrackedCollision'; readonly paths: readonly string[] }
  | { readonly kind: 'localChangesWouldBeOverwritten'; readonly paths: readonly string[] }
  | { readonly kind: 'inProgressOperation'; readonly operation: InProgressOperation };

export interface StashPopPreflight {
  readonly stashSha: string;
  readonly stashIndex: number;
  readonly targetSha: string;
  /** Always predicted with `--merge-base=<stash^>` (probe 2) — never omit this, see
   *  `MergeOutcomePrediction`'s own callers in `repoService.ts`. */
  readonly prediction: RevertPrediction;
  readonly blockers: readonly StashPopBlocker[];
  readonly verdict: 'clean' | 'willConflict' | 'blocked';
}

/** `stash branch <name> <sha>` gets no pop prediction — checking out the stash's base then
 *  applying it against that same base is clean by construction — but it is still
 *  non-atomic on failure (no auto-rollback), which is why this still has a `checkout`
 *  pre-flight nested in it: the branch-creation half can be blocked exactly like any checkout. */
export interface StashBranchPreflight {
  readonly name: {
    readonly valid: boolean;
    readonly error: string | undefined;
    readonly exists: boolean;
  };
  readonly checkout: CheckoutPreflight;
  readonly verdict: 'clean' | 'invalidName' | 'blocked';
}

// ---------------------------------------------------------------------------------------
// P10 — reset and cherry-pick pre-flight (§7.7/§7.13). Both are wire-carried.
// ---------------------------------------------------------------------------------------

export interface ResetPreflight {
  /** Resolved sha of the target and its subject — the dialog names what it is moving TO. */
  readonly target: string;
  readonly targetSubject: string;
  readonly mode: ResetMode;
  readonly currentHead: string;
  /** `null` on a detached HEAD — §7.7's "moving nothing but HEAD" (hard part 8). */
  readonly branch: string | null;
  /** Both halves of `rev-list --count --left-right <target>...HEAD` in one spawn (probe 4).
   *  `leaving` is §7.7's stated count; `gaining` is what makes a diverged target legible. */
  readonly leaving: number;
  readonly gaining: number;
  /** Up to 10, from a second spawn, and only when `leaving > 0`. `leavingTruncated` when the
   *  real count exceeds the cap. */
  readonly leavingCommits: readonly { readonly sha: string; readonly subject: string }[];
  readonly leavingTruncated: boolean;
  readonly dirty: {
    readonly staged: readonly string[];
    readonly unstaged: readonly string[];
    readonly untracked: readonly string[];
  };
  /** Probe 1: what `--hard` will actually destroy — staged ∪ unstaged tracked paths ∪
   *  staged-but-uncommitted new files. **Excludes untracked and ignored files**, which `--hard`
   *  leaves alone. Empty for `soft`/`mixed`, always. */
  readonly destroys: readonly string[];
  readonly inProgress: InProgressOperation | null;
  /** hard part 2: `mode === "hard" && destroys.length > 0`. */
  readonly requiresTypedConfirmation: boolean;
  /** §7.7's "stash first", offered whenever `destroys` is non-empty. A stash-then-stop, NOT
   *  P9's `stashAndCarry` (hard part 3) — the union member name says so. */
  readonly routes: readonly 'stashFirst'[];
  readonly verdict: 'clean' | 'destructive' | 'blocked';
  readonly blockers: readonly ('inProgressOperation' | 'unknownTarget')[];
}
