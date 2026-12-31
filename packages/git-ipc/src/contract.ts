/**
 * Type map every transport and the UI client are checked against; each entry has a producer and a
 * consumer.
 */

// Structural copies of core wire types.

export type HeadState =
  | { readonly kind: 'branch'; readonly name: string }
  | { readonly kind: 'detached'; readonly sha: string }
  | { readonly kind: 'unborn'; readonly name: string };

/** Durable review-session snapshot: identifiers only, never commit or diff data. */
export interface ReviewSessionSnapshot {
  readonly branch: string;
  readonly baseOverride: string | null;
  readonly pane: 'commits' | 'files' | 'comments';
  readonly listMode: 'tree' | 'flat';
  readonly filter: string;
  readonly diffMode: 'sinceReview' | 'range';
}

export type DecorationRef =
  | { readonly kind: 'branch'; readonly name: string; readonly isHead: boolean }
  | { readonly kind: 'remoteBranch'; readonly name: string }
  | { readonly kind: 'tag'; readonly name: string }
  | { readonly kind: 'head' }
  | { readonly kind: 'stash'; readonly index: number };

/** Per-repo display settings, server-stored; every leaf is scoped by repoId. */
export interface RepoSettingsSnapshot {
  readonly 'kiraSpace.graph.pageSize': number;
  readonly 'kiraSpace.graph.scope': 'all' | 'head';
  readonly 'kiraSpace.stash.showInGraph': boolean;
  readonly 'kiraSpace.stash.includeUntracked': boolean;
  readonly 'kiraSpace.review.baseCandidates': readonly string[];
  readonly 'kiraSpace.pull.strategy': 'auto' | 'ff-only' | 'merge' | 'rebase';
  /**
   * Git host supplying change-request status: `auto` (detect from origin), `off` (lookups answer
   * `{kind:'disabled'}`) or a provider id.
   */
  readonly 'kiraSpace.gitHost.provider': string;
  /**
   * One command-line string, never a path or argv; empty disables it. Repo table only; Kira Space
   * writes it, repoSettings.set refuses it (E_READ_ONLY).
   */
  readonly 'kiraSpace.worktree.prepareScript': string;
  /** Pure UX: pre-fills `WorktreeDialog`'s path field. Never a security boundary. */
  readonly 'kiraSpace.worktree.basePath': string;
  /** Client-side only: the server never reads it, so a stale value can only show the dialog. */
  readonly 'kiraSpace.checkout.autoStash': boolean;
}

/**
 * `RepoSettingsSnapshot`'s `.partial()` shape: `repoSettings.set`'s request, so the dialog patches
 * only the changed field.
 */
export type RepoSettingsPatch = Partial<
  Omit<RepoSettingsSnapshot, 'kiraSpace.worktree.prepareScript'>
>;

export interface RepoSummary {
  readonly repoId: string;
  readonly root: string;
  readonly gitDir: string;
  readonly commonDir: string;
  readonly isBare: boolean;
  readonly isLinkedWorktree: boolean;
  readonly head: HeadState;
}

export interface RepoCandidate {
  readonly path: string;
  readonly label: string;
}

/** Structural copy of `core`'s identity; `commit.detail`'s result embeds it. */
export interface CommitIdentity {
  readonly name: string;
  readonly email: string;
  readonly timestamp: number; // unix seconds
}

/**
 * Diff model: structural copies of `core/src/model/diff.ts` and parts of
 * `core/src/model/commit.ts`.
 */
export interface CommitTrailer {
  readonly token: string;
  readonly value: string;
}

export type FileChangeKind =
  | 'added'
  | 'modified'
  | 'deleted'
  | 'renamed'
  | 'copied'
  | 'typeChanged'
  | 'unmerged';

export interface FileChange {
  readonly kind: FileChangeKind;
  readonly path: string;
  /**
   * `renamed`/`copied` only. A per-file diff of a rename must name both paths in its pathspec, or
   * git renders a whole-file add.
   */
  readonly originalPath: string | undefined;
  readonly similarity: number | undefined;
}

/** `%G?` raw signature-verification code. */
export type SignatureStatus = 'G' | 'B' | 'U' | 'X' | 'Y' | 'R' | 'E' | 'N';

export type DiffLineKind = 'context' | 'add' | 'del';

export interface DiffLine {
  readonly kind: DiffLineKind;
  readonly text: string;
  readonly oldLine: number | undefined;
  readonly newLine: number | undefined;
  readonly noNewlineAtEof: boolean;
}

export interface DiffHunk {
  readonly oldStart: number;
  readonly oldLines: number;
  readonly newStart: number;
  readonly newLines: number;
  /** Text git puts after the closing `@@`, shown in the hunk header row. */
  readonly heading: string;
  readonly lines: readonly DiffLine[];
}

export type FileDiffBody =
  | { readonly kind: 'text'; readonly hunks: readonly DiffHunk[] }
  | {
      readonly kind: 'binary';
      readonly oldBytes: number | undefined;
      readonly newBytes: number | undefined;
    }
  | { readonly kind: 'lfsPointer'; readonly oid: string; readonly bytes: number }
  | { readonly kind: 'tooLarge'; readonly bytes: number; readonly limitBytes: number }
  | { readonly kind: 'empty'; readonly reason: 'modeChangeOnly' | 'identical' };

/** Wire-only, produced by the `editor.goToFile` handler; no `core` counterpart. */
export type GoToFileOutcome =
  | { readonly kind: 'liveFile'; readonly path: string; readonly line: number }
  | {
      readonly kind: 'virtualBlob';
      readonly path: string;
      readonly rev: string;
      readonly line: number;
    }
  | { readonly kind: 'unavailable'; readonly reason: 'notInRevision' | 'binary' | 'tooLarge' };

/** Packed, transferable form of `CommitStore` rows; payload of `GraphChunk.commits`. */
export interface PackedCommitChunk {
  readonly from: number;
  readonly to: number;
  readonly shaWidthBytes: number;
  /** `(to - from) * shaWidthBytes` bytes. */
  readonly shas: ArrayBuffer;
  /** `Uint32Array`, `(to - from) + 1` chunk-relative CSR offsets. */
  readonly parentOffsets: ArrayBuffer;
  /** Binary shas in CSR order; parents travel as shas, not row indices. */
  readonly parentShas: ArrayBuffer;
  /** `Uint32Array`, 4 per row (author and committer name, email), into `dictionary`. */
  readonly identityIds: ArrayBuffer;
  /** `Uint32Array`, 2 per row (author, committer time). */
  readonly times: ArrayBuffer;
  readonly subjectBytes: ArrayBuffer;
  readonly subjectOffsets: ArrayBuffer;
  /**
   * First dictionary id this chunk defines; the receiver's interner must be at exactly this size,
   * else the chunk is out of order.
   */
  readonly dictionaryBase: number;
  /** Strings interned since `dictionaryBase`: a delta, not the whole dictionary. */
  readonly dictionary: readonly string[];
  readonly decorations: readonly (readonly [row: number, refs: readonly DecorationRef[]])[];
}

// Structural copies of `packages/core` ref, operation, status and preflight types.

export type RefKind = 'branch' | 'remoteBranch' | 'tag';

export interface RefTrack {
  readonly ahead: number;
  readonly behind: number;
}

/**
 * Tagger and subject of an annotated tag; `undefined` for a lightweight one, whose
 * `%(contents:subject)` is the commit's and would read as a fake annotation.
 */
export interface TagAnnotation {
  readonly tagger: string;
  readonly date: number; // unix seconds
  readonly subject: string;
  /** Full tag message body, populated only by the tags-only scope's spawn. */
  readonly body: string;
}

export interface RefRow {
  readonly refname: string; // refs/heads/main
  readonly kind: RefKind;
  readonly shortName: string; // main, origin/main, v1.2.0
  readonly objectId: string;
  readonly peeledObjectId: string | undefined; // %(*objectname); annotated tags only
  readonly upstream: string | undefined;
  readonly track: RefTrack | 'gone' | undefined;
  readonly committerDate: number;
  readonly isHead: boolean;
  /**
   * Worktree path holding this branch when not this session's own. `%(worktreepath)` is set for
   * both, so the service subtracts its toplevel.
   */
  readonly checkedOutIn: string | undefined;
  readonly annotation: TagAnnotation | undefined;
}

export type InProgressKind =
  | 'merge'
  | 'cherryPick'
  | 'revert'
  | 'rebase'
  | 'bisect'
  | 'unmergedOnly';

export interface InProgressOperation {
  readonly kind: InProgressKind;
  /** MERGE_HEAD, CHERRY_PICK_HEAD, REVERT_HEAD, or rebase's `onto`. */
  readonly otherSha: string | undefined;
  /** rebase only: `rebase-merge/head-name`. */
  readonly headName: string | undefined;
  readonly conflictedPaths: readonly string[];
  /** True only where `git <op> --continue` exists; false for bisect and unmergedOnly. */
  readonly canContinue: boolean;
  readonly canAbort: boolean;
  /**
   * `.git/sequencer/` present: a multi-commit revert or cherry-pick, where --abort gives
   * all-or-nothing.
   */
  readonly isSequence: boolean;
  /**
   * Continue is enabled only at 0; separate from `conflictedPaths.length` so a host capping the
   * path list cannot enable it.
   */
  readonly unmergedCount: number;
  readonly canSkip: boolean;
}

/**
 * Set only while auto-fetch is stopped by a permanent failure; a successful explicit fetch or pull
 * clears it. `message` is the first stderr line.
 */
export interface AutoFetchStatus {
  readonly state: 'stopped';
  readonly kind: OpErrorKind;
  readonly message: string;
  readonly at: string;
}

export interface StatusSummary {
  readonly head: HeadState;
  readonly upstream:
    | { readonly name: string; readonly ahead: number; readonly behind: number }
    | undefined;
  readonly counts: {
    readonly staged: number;
    readonly unstaged: number;
    readonly untracked: number;
    readonly unmerged: number;
  };
  readonly isClean: boolean;
  /** Capped list; `dirtyTruncated` says it was cut. The UI must name exact files. */
  readonly dirtyPaths: readonly string[];
  readonly dirtyTruncated: boolean;
  readonly inProgress: InProgressOperation | null;
  readonly autoFetch: AutoFetchStatus | null;
}

export type CheckoutBlocker =
  | { readonly kind: 'blockedByTracked'; readonly paths: readonly string[] }
  | { readonly kind: 'blockedByUntracked'; readonly paths: readonly string[] }
  | { readonly kind: 'inProgressOperation'; readonly operation: InProgressOperation }
  | { readonly kind: 'worktreeConflict'; readonly branch: string; readonly worktreePath: string };

export interface CheckoutPreflight {
  readonly target: { readonly kind: RefKind | 'sha'; readonly name: string };
  /**
   * True when the result is a detached HEAD: tag, raw sha, or detached remote-tracking checkout.
   */
  readonly detaches: boolean;
  /**
   * Set when landing on a branch means creating one tracking a remote (DWIM, probe P7); surfaced as
   * an explicit choice.
   */
  readonly createsTracking: { readonly branch: string; readonly upstream: string } | undefined;
  /** D \ T: local changes that survive the switch. */
  readonly carried: readonly string[];
  readonly blockers: readonly CheckoutBlocker[];
  /**
   * "cleanCarry": still no prompt, but the confirmation copy differs and the UI announces what
   * carried.
   */
  readonly verdict: 'clean' | 'cleanCarry' | 'blocked';
  /**
   * Routes the UI may offer for `blocked`: `"discard"` (absent with an untracked block),
   * `"stashAndCarry"`, `"autoStash"` (never popped), `"detachHere"` (`worktreeConflict` blocker on
   * a `switch`).
   */
  readonly routes: readonly ('discard' | 'stashAndCarry' | 'autoStash' | 'detachHere')[];
}

// Stash: its own request, never part of `refs.list`.

export interface StashEntry {
  readonly index: number;
  readonly sha: string;
  readonly baseSha: string;
  readonly baseSubject: string;
  readonly indexSha: string;
  readonly untrackedSha: string | undefined;
  readonly message: string;
  readonly branch: string | null;
  readonly timestamp: number;
  readonly fileCount: number;
  readonly includedUntracked: boolean;
}

export interface StashBranchPreflight {
  readonly name: {
    readonly valid: boolean;
    readonly error: string | undefined;
    readonly exists: boolean;
  };
  /**
   * The `checkout -b <name> <stash>^` half. No pop prediction: the branch starts at the stash's
   * base, so apply is clean.
   */
  readonly checkout: CheckoutPreflight;
  readonly verdict: 'clean' | 'invalidName' | 'blocked';
}

// Worktree support: original design, no upstream copy.

/**
 * `worktree.list` entry, crossed with this session's identity and other connections'. Never cached:
 * the watcher's `commonDir/worktrees` blind spot would make it stale.
 */
export interface WorktreeEntry {
  readonly path: string;
  readonly head: string | null;
  readonly branch: string | null;
  readonly isBare: boolean;
  readonly isDetached: boolean;
  readonly isMain: boolean;
  readonly isCurrent: boolean;
  readonly locked: { readonly reason: string } | null;
  readonly prunable: { readonly reason: string } | null;
  readonly openElsewhere: boolean;
}

/**
 * `preflight.worktreeAdd` blockers in Go classifier order. All applicable blockers are reported.
 */
export type WorktreeAddBlocker =
  | { readonly kind: 'invalidPath'; readonly path: string }
  | { readonly kind: 'pathExists'; readonly path: string }
  | {
      readonly kind: 'branchCheckedOutElsewhere';
      readonly branch: string;
      readonly worktreePath: string;
    }
  | { readonly kind: 'branchExists'; readonly branch: string }
  | { readonly kind: 'unknownStartPoint'; readonly startPoint: string };

/**
 * `preflight.worktreeAdd` notes: informational, never gate `verdict`. `pathInsideRepo` is legal in
 * git.
 */
export type WorktreeAddNote =
  | { readonly kind: 'pathInsideRepo'; readonly path: string }
  | { readonly kind: 'parentDirectoryMissing'; readonly path: string }
  | { readonly kind: 'detachedHead'; readonly path: string };

export interface WorktreeAddPreflight {
  readonly path: string;
  readonly mode: 'existingBranch' | 'newBranch' | 'detach';
  readonly branch: string | undefined;
  readonly blockers: readonly WorktreeAddBlocker[];
  readonly notes: readonly WorktreeAddNote[];
  readonly verdict: 'clean' | 'blocked';
  /**
   * `["detachHere"]` iff `branchCheckedOutElsewhere` is the sole blocker. Offered, never taken
   * automatically.
   */
  readonly routes: readonly 'detachHere'[];
}

/**
 * `preflight.worktreeRemove` blockers. `notAWorktree` is the security check against a destructive
 * command on a caller-supplied path; reported first. The rest have no force route.
 */
export type WorktreeRemoveBlocker =
  | { readonly kind: 'notAWorktree'; readonly path: string }
  | { readonly kind: 'mainWorktree' }
  | { readonly kind: 'currentWorktree' }
  | { readonly kind: 'openInAnotherWindow' }
  | { readonly kind: 'locked'; readonly reason: string };

export interface WorktreeRemovePreflight {
  readonly path: string;
  readonly blockers: readonly WorktreeRemoveBlocker[];
  readonly requiresTypedConfirmation: boolean;
  /**
   * Fingerprint of the uncommitted set, only when `requiresTypedConfirmation`; the server refuses a
   * mismatch against a fresh status read.
   */
  readonly confirmToken: string | undefined;
  readonly routes: readonly 'force'[];
  readonly verdict: 'clean' | 'dirty' | 'blocked';
}

// Remote-op vocabulary and pull/push pre-flight.

export type PullStrategy = 'ff-only' | 'merge' | 'rebase';

export type PullStrategySource =
  | 'explicit'
  | 'setting' // kiraSpace.pull.strategy
  | 'branchConfig' // branch.<name>.rebase
  | 'pullConfig' // pull.rebase / pull.ff
  | 'default'; // kira-space's own ff-only fallback

/**
 * Which remote operation `remote.run` performs. One key, five kinds, not a fifth arm of `op.run`.
 */
export type RemoteOpKind = 'fetch' | 'push' | 'pull' | 'forcePush' | 'deleteRemoteBranch';

export interface RefUpdate {
  readonly ref: string;
  readonly from: string | null; // null = created
  readonly to: string | null; // null = deleted
  readonly forced: boolean;
}

/** Autostash seam; always empty for now. */
export type PullRoute = 'stashAndCarry';

export type PullBlocker = 'dirtyNonFastForward';

export interface PullPreflight {
  readonly strategy: PullStrategy;
  readonly source: PullStrategySource;
  /**
   * True only when `strategy` is `rebase`, `source` is `branchConfig` or `pullConfig`, and the
   * winning key holds `merges`/`m`.
   */
  readonly rebaseMerges: boolean;
  readonly upstream: string | null;
  readonly ahead: number;
  readonly behind: number;
  readonly dirty: boolean;
  /** Always empty; see `PullRoute`. */
  readonly routes: readonly PullRoute[];
  readonly blockers: readonly PullBlocker[];
}

export interface PushPreflight {
  readonly upstream: string | null;
  readonly wouldSetUpstream: boolean;
  readonly ahead: number;
  readonly behind: number;
  /** Remote-tracking sha the lease is checked against; `null` when the ref does not exist yet. */
  readonly remoteTip: string | null;
  readonly protectedBy: string | null;
  readonly fastForward: boolean;
  /**
   * Branch a force-push lands on: the resolved upstream, which can differ from the local one;
   * `ForcePushDialog.vue` gates its typed confirmation on it.
   */
  readonly resolvedBranch: string;
}

/**
 * One request key for all five `RemoteOpKind`s. `confirmToken` is only for a protected-branch
 * force-push/delete: the typed branch name, checked server-side against `protectedBranches`.
 */
export interface RemoteOpParams {
  readonly repoId: string;
  readonly kind: RemoteOpKind;
  readonly remote: string;
  readonly branch: string | undefined;
  readonly setUpstream: boolean;
  readonly prune: boolean;
  readonly pruneTags: boolean;
  readonly strategy: PullStrategy | undefined;
  /**
   * `pull` + `strategy: "rebase"` only. `true` runs `git rebase --rebase-merges`;
   * `false`/`undefined` a plain rebase.
   */
  readonly rebaseMerges: boolean | undefined;
  /**
   * `forcePush` only: the `PushPreflight.remoteTip` shown. The server re-reads the ref and fails
   * with `LeaseViolation` on mismatch: auto-fetch can satisfy git's lease against a stale tip.
   */
  readonly expectedRemoteTip: string | null | undefined;
  /**
   * forcePush only: true selects plain --force; false/undefined the lease-based --force-with-lease
   * --force-if-includes.
   */
  readonly plainForce: boolean | undefined;
  readonly confirmToken: string | undefined;
}

export interface RemoteOpResult {
  readonly ok: boolean;
  readonly error:
    | {
        readonly kind: OpErrorKind;
        readonly message: string;
        /** HookRejected only: the hook's `remote:` output, prefix stripped. */
        readonly remoteMessage: string | undefined;
      }
    | undefined;
  readonly updates: readonly RefUpdate[];
  readonly head: HeadState;
  readonly inProgress: InProgressOperation | null;
}

/** `remote.progress` payload: one op's live stderr, parsed (`git/src/progress.ts`). */
export interface RemoteProgress {
  readonly repoId: string;
  readonly phase: string;
  readonly percent: number | undefined;
  readonly done: number | undefined;
  readonly total: number | undefined;
  readonly remote: boolean;
}

export type OpRequest =
  | {
      readonly kind: 'checkout';
      readonly target: string;
      readonly mode: 'switch' | 'detach';
      /**
       * The "discard" route: `git switch --discard-changes`. Cannot clear an untracked block (probe
       * P9); the UI never offers it for one.
       */
      readonly discardLocalChanges: boolean;
      /**
       * Whole-tree `stash push [-u]` tagged with the branch so a dirty tree cannot block the
       * switch; never popped. Exclusive with `discardLocalChanges`.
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
       * Present means annotated (`-a -m`). On `force`, an annotated tag must re-supply it or `-f`
       * downgrades it to lightweight (probe P3).
       */
      readonly message: string | undefined;
      readonly force: boolean;
    }
  | { readonly kind: 'tagDelete'; readonly name: string }
  | { readonly kind: 'tagPush'; readonly remote: string; readonly names: readonly string[] | 'all' }
  | { readonly kind: 'tagDeleteRemote'; readonly remote: string; readonly name: string }
  | {
      readonly kind: 'stashPush';
      readonly message: string | undefined;
      readonly includeUntracked: boolean;
      readonly keepIndex: boolean;
      /** Joined after a literal `--`. Empty means the whole worktree. */
      readonly paths: readonly string[];
    }
  /** `apply` accepts a raw sha: addressed by sha, no index guard. */
  | { readonly kind: 'stashApply'; readonly sha: string; readonly restoreIndex: boolean }
  /**
   * `pop` refuses a raw sha, so argv uses `stash@{index}` and the service verifies `rev-parse
   * stash@{index} === sha` just before writing.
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
   * Always an explicit commit-ish (bare `worktree add <path>` names a branch after the basename).
   * No `force`: its only use is the hazard `branchCheckedOutElsewhere` prevents.
   */
  | {
      readonly kind: 'worktreeAdd';
      readonly path: string;
      readonly mode: 'existingBranch' | 'newBranch' | 'detach';
      readonly branch: string | undefined;
      readonly startPoint: string | undefined;
    }
  /**
   * `force`/`confirmToken` are re-checked host-side, never trusted from the client: `force` only
   * when the fresh preflight verdict is `"dirty"`, `confirmToken` must equal its fingerprint.
   */
  | {
      readonly kind: 'worktreeRemove';
      readonly path: string;
      readonly force: boolean;
      readonly confirmToken: string | undefined;
    };

/**
 * Every `WireError.code` the git RPC emits, from Go (`internal/ipcerr`, `gitrpc`, `graphplane`) and
 * this package's server. Keep in step with `apps/kira-space/internal/gitrpc/contract.go`.
 */
export type WireErrorCode =
  | 'E_BAD_REQUEST'
  | 'E_INTERNAL'
  | 'E_UNKNOWN_METHOD'
  | 'E_READ_ONLY'
  | 'E_TOO_LARGE'
  | 'E_FRAME_TOO_LARGE'
  | 'E_GIT_NOT_A_REPOSITORY'
  | 'E_GIT_PERMISSION_DENIED'
  | 'E_GIT_CANCELLED'
  | 'E_GIT_TIMEOUT'
  | 'E_GIT_UNKNOWN'
  | 'E_GIT_UNAVAILABLE';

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
  /** The bare `--force-with-lease` lease was violated (`(stale info)`). */
  | 'LeaseViolation'
  /**
   * `--force-if-includes` caught a remote move fetched but not integrated. Distinct from
   * `LeaseViolation`: the remedies differ.
   */
  | 'RemoteRefUpdated'
  | 'NetworkFailed'
  | 'RemoteNotFound'
  /**
   * `remote.run` confirmation token for a protected-branch force-push/delete absent or mismatched.
   */
  | 'ProtectedBranch'
  | 'Cancelled'
  /**
   * Pop/apply merged with conflicts: classified from `exitCode !== 0` plus unmerged paths on status
   * read (a conflicting pop writes stdout only). Stash is kept.
   */
  | 'StashConflict'
  /**
   * `--index` onto an already-conflicted index. Distinct from `StashConflict`: retry with
   * `restoreIndex: false`.
   */
  | 'StashIndexConflict'
  /**
   * Untracked files block restoring the stash's untracked half: the one non-atomic failure; the
   * tracked half is applied, stash kept.
   */
  | 'StashUntrackedCollision'
  /**
   * The typed confirmation for a destructive `worktreeRemove` was absent or mismatched, re-checked
   * host-side.
   */
  | 'ConfirmationRequired'
  /**
   * `fatal: cannot remove a locked working tree`. Distinct from `LockHeld`: the remedy is to
   * unlock.
   */
  | 'WorktreeLocked'
  /**
   * Pull's integrate phase re-checks HEAD is still the starting branch: a long fetch lets another
   * window check out a different one.
   */
  | 'BranchChanged'
  | 'Unknown';

export interface OpResult {
  readonly ok: boolean;
  readonly error: { readonly kind: OpErrorKind; readonly message: string } | undefined;
  /**
   * Read back after the op, success or failure: closes the window before the watcher's debounce.
   */
  readonly head: HeadState;
  readonly inProgress: InProgressOperation | null;
}

export type GitStatus =
  | { readonly kind: 'ok'; readonly path: string; readonly version: string }
  | { readonly kind: 'notFound'; readonly probed: readonly string[] }
  | {
      readonly kind: 'tooOld';
      readonly path: string;
      readonly detected: string;
      readonly required: string;
      readonly settingId: string;
    }
  | { readonly kind: 'unusable'; readonly path: string; readonly reason: string };

// Go server's real `app.init` result; `ResultOf<'app.init'>` drops `serverVersion`. Mirrors
// internal/gitrpc/wire.go's AppInitResult.
export interface ServerAppInitResult {
  readonly serverVersion: string;
  readonly git: GitStatus;
  /** Kira Space's app-wide `appearance.dateFormat`. */
  readonly dateFormat: 'relative' | 'absolute';
}

// Change-request links: structural copy of internal/githost.Status/ChangeRequest, kept honest by
// hand.

/**
 * "ok" = installed, authenticated and answered; "notFound" = unusable; "unauthenticated" = host
 * does not know the user; "forbidden" = host refused (`reason` says why).
 */
export interface HostStatus {
  readonly kind: 'ok' | 'notFound' | 'unauthenticated' | 'forbidden';
  readonly path?: string;
  readonly version?: string;
  readonly host?: string;
  readonly account?: string;
  readonly reason?: string;
}

/**
 * One change request. `state` is derived server-side: the host reports only open or closed;
 * "merged" and "draft" are computed.
 */
export interface ChangeRequestRecord {
  readonly number: number;
  readonly title: string;
  /** Never render as a clickable link; use `changeRequest.openExternal`. */
  readonly url: string;
  readonly state: 'open' | 'draft' | 'merged' | 'closed';
  readonly headRef: string;
  readonly headSha: string;
  readonly baseRef: string;
  /** Unix milliseconds. */
  readonly updatedAt: number;
  readonly draft?: boolean;
  readonly reviewDecision?: 'APPROVED' | 'CHANGES_REQUESTED' | 'REVIEW_REQUIRED';
  readonly checksState?: 'SUCCESS' | 'FAILURE' | 'PENDING' | 'ERROR' | 'EXPECTED';
}

export interface BranchChangeRequest {
  readonly name: string;
  readonly changeRequest: ChangeRequestRecord;
}

/**
 * Persisted index served from SQLite. `complete` means every change request was ingested, so an
 * unlisted branch has none.
 */
export interface ChangeRequestIndex {
  readonly complete: boolean;
  readonly syncedAt: number;
  readonly branches: readonly BranchChangeRequest[];
}

/**
 * Shared result of `commit.resolveChangeRequests`/`branch.resolveChangeRequest`; `"disabled"`
 * covers provider `off` and no remote on a known host, rendered as nothing. Names one code host
 * provider (`githost.Info`).
 */
export interface GitHostInfo {
  readonly id: string;
  /** "GitHub". */
  readonly label: string;
  readonly changeRequest: string;
  /** "pull request" — mid-sentence. */
  readonly changeRequestNoun: string;
  /** "PR". */
  readonly changeRequestShort: string;
  /** Empty when the host needs no CLI. */
  readonly cli: string;
}

export type ChangeRequestLookup =
  | { readonly kind: 'ok'; readonly changeRequests: readonly ChangeRequestRecord[] }
  | { readonly kind: 'disabled' }
  | { readonly kind: 'unavailable'; readonly status: HostStatus };

export type ChangeRequestReviewEvent = 'approve' | 'comment' | 'requestChanges';

/** `disabled`: host off, no provider, or one that cannot review. `none`: no change request. */
export type ChangeRequestReviewState =
  | { readonly kind: 'disabled' }
  | { readonly kind: 'none' }
  | { readonly kind: 'unavailable'; readonly status: HostStatus }
  | {
      readonly kind: 'ok';
      readonly host: GitHostInfo;
      readonly number: number;
      readonly title: string;
      readonly state: ChangeRequestRecord['state'];
      /** The head the host shows now; a submitted review applies to it. */
      readonly headSha: string;
      /** '' when the branch is gone. */
      readonly localHeadSha: string;
      readonly author: string;
      readonly viewer: string;
      /** The viewer opened it: the host refuses approve and request changes. */
      readonly own: boolean;
    };

export type ChangeRequestPostResult =
  | { readonly kind: 'ok' }
  | { readonly kind: 'disabled' }
  | { readonly kind: 'unavailable'; readonly status: HostStatus };

/** `headMoved`: the host head is not `headSha`; nothing posted. */
export type ChangeRequestLineCommentResult =
  | ChangeRequestPostResult
  | { readonly kind: 'headMoved'; readonly headSha: string };

export type RepoOpenResult =
  | { readonly kind: 'ok'; readonly repo: RepoSummary }
  | { readonly kind: 'notARepository'; readonly path: string }
  | { readonly kind: 'gitUnavailable'; readonly git: GitStatus };

// Branch review: structural copies of `core`'s `model/review.ts`.

/**
 * Short ref names as the UI shows them, never full refnames or ids: a sha in `base` would make how
 * it resolved unanswerable.
 */
export interface CommitRange {
  readonly base: string;
  readonly branch: string;
}

export type BaseResolutionReason =
  /** Step 1: the branch's upstream, when it names a different branch. */
  | 'upstream'
  /** Step 2: `origin/HEAD`, or the first existing `review.baseCandidates` member. */
  | 'defaultBranch'
  /** Picked from the header picker; resolution skipped. */
  | 'override'
  /** Step 3: nothing detected; `base` is null, no walk opens. */
  | 'none';

/** Decided before the first row paints; cannot be inferred from an empty walk. */
export type ReviewRangeState =
  | { readonly kind: 'ready'; readonly commitCount: number }
  /** `rev-list --count` is 0: fully merged, or the branch is the base. The UI names both refs. */
  | { readonly kind: 'empty' }
  /** `merge-base` found nothing: the range would list the branch's whole history as new. */
  | { readonly kind: 'unrelated' }
  /** No base; only paired with `reason: "none"`. */
  | { readonly kind: 'ask' };

/**
 * One header-picker shortlist entry with the reason it is offered. The full list comes from
 * `refs.list`.
 */
export interface BaseCandidate {
  readonly ref: string;
  readonly kind: RefKind;
  /** Never "override": a candidate is detected, not chosen. */
  readonly reason: Exclude<BaseResolutionReason, 'override' | 'none'>;
}

export interface BaseResolution {
  readonly branch: string;
  readonly base: string | null;
  readonly reason: BaseResolutionReason;
  readonly range: ReviewRangeState;
  readonly candidates: readonly BaseCandidate[];
}

// Incremental review: review.db's per-file "last reviewed" state, three-tier delta selection and
// partial ranges.

/**
 * 1-based, inclusive. New-side (branch-tip) line numbers on the wire; stored ranges are projected
 * forward first.
 */
export interface LineRange {
  readonly start: number;
  readonly end: number;
}

export interface ReviewFileStatus {
  readonly kind: 'none' | 'partial' | 'full';
  /** Branch-tip content differs from the snapshot recorded against. Always `false` for `'none'`. */
  readonly changedSinceReview: boolean;
  readonly reviewedAt: number | undefined; // unix millis
  readonly reviewedAtSha: string | undefined;
}

/**
 * One block of reviewed lines that left the current content. `range` is in the snapshot's line
 * numbers; `null` text for a non-text whole-file entry.
 */
export interface ReviewRemovedEntry {
  readonly id: string;
  readonly origin: 'commit' | 'working';
  readonly path: string;
  readonly reviewedAt: number; // unix millis
  readonly reviewedAtSha: string;
  readonly contentKind: 'text' | 'binary' | 'tooLarge';
  readonly range: LineRange | null;
  readonly text: string | null;
  readonly truncated: boolean;
  readonly removedAt: number; // unix millis
}

export interface ReviewFileEntry {
  readonly change: FileChange;
  readonly review: ReviewFileStatus;
}

/**
 * Which mechanism answered "what changed since the snapshot". Reported even in `mode: "range"`: it
 * also produced `reviewedRanges`' projection.
 */
export type ReviewDeltaSource =
  /** Never reviewed: the delta is the whole range diff. */
  | 'noSnapshot'
  /** Blob-oid equality: nothing changed, no diff ran. */
  | 'unchanged'
  | 'fast'
  /** History rewritten; the stored blob was diffed with `diff --no-index`. */
  | 'slow'
  /** Reviewed, but no content stored and the sha no longer resolves. */
  | 'snapshotUnavailable';

export type ReviewDiffMode = 'range' | 'sinceReview';

// Inline AI review comments: a flat annotation table anchored to the revision read and projected
// forward on read. No upstream equivalent.

export type CommentAnchor =
  /** File byte-identical to when written; lines current. */
  | 'exact'
  /** Lines moved and were mapped forward through a real diff; lines current. */
  | 'projected'
  /** Commented lines no longer exist; `range` is as of `anchorSha`. */
  | 'removed'
  /** History rewritten, no mapping; `range` is as of `anchorSha`. */
  | 'stale'
  /** Written against uncommitted worktree content; `range` is as of that content. */
  | 'uncommitted';

export type ReviewCommentOrigin = 'commit' | 'working';

export interface ReviewComment {
  readonly id: string;
  readonly path: string;
  /**
   * Requested revision's coordinates for `exact`/`projected`, `anchorSha`'s for `removed`/`stale`.
   */
  readonly range: LineRange;
  readonly body: string;
  readonly anchor: CommentAnchor;
  readonly anchorSha: string;
  readonly createdAt: number; // unix millis
  readonly kind: ReviewCommentKind;
  readonly state: ReviewCommentState;
  /** The thread, oldest first. */
  readonly replies: readonly ReviewReply[];
  readonly sentAt: number | null;
  /** `working` = written on uncommitted worktree content. */
  readonly origin: ReviewCommentOrigin;
}

export interface ReviewReply {
  readonly id: string;
  readonly author: ReviewReplyAuthor;
  readonly body: string;
  readonly at: number; // unix millis
}

export type ReviewReplyAuthor = 'agent' | 'user';
export type ReviewCommentKind = 'change' | 'question';
export type ReviewCommentState = 'open' | 'addressed';

// Search: structural copy of `packages/core`'s `search/query.ts`, minus `scope` (the tail scan is
// commits-only; Refs/Both resolve client-side).

export interface SearchQueryParams {
  readonly text: string;
  readonly caseSensitive: boolean;
  readonly wholeWord: boolean;
  readonly regex: boolean;
}

export type SearchMatchField =
  | 'subject'
  | 'body'
  | 'authorName'
  | 'authorEmail'
  | 'committerName'
  | 'committerEmail'
  | 'sha';

/**
 * Enough for a dropdown row without a second round trip; the scan reads gigabytes, only these
 * capped hits cross the wire.
 */
export interface CommitSearchHit {
  readonly sha: string;
  readonly subject: string;
  readonly authorName: string;
  readonly authorEmail: string;
  readonly authorTime: number;
  readonly fields: readonly SearchMatchField[];
}

export type SearchRunResult =
  | {
      readonly kind: 'ok';
      readonly hits: readonly CommitSearchHit[];
      /** Exact count over every commit scanned, not `hits.length`. */
      readonly total: number;
      readonly truncated: boolean;
      readonly scanned: number;
      /** `false`: the host-side time box fired before git's own end. */
      readonly complete: boolean;
    }
  /**
   * Never thrown. Go's regexp2 rejected the client's pattern; the loaded-commit half is unaffected,
   * only the unwalked tail is missing.
   */
  | { readonly kind: 'invalidPattern'; readonly message: string };

/**
 * Host's route into a mounted git-ui: every mutating command that is not a host-side `OpsState`
 * implementation funnels through this event.
 */
export type UiActionKind =
  /**
   * Host to the Comments pane after an editor-side comment add/delete, so the sidebar list updates
   * without switching panes.
   */
  | 'refreshReviewComments'
  /**
   * "Open in graph" from the review diff toolbar: reveals and selects the commit in `ui.action`'s
   * `target`. Host to webview only.
   */
  | 'revealCommit';

// The contract.

export type Contract = {
  requests: {
    'app.init': {
      params: Record<string, never>;
      result: {
        git: GitStatus;
        /** App-wide date format; the UI falls back to its persisted preference when absent. */
        dateFormat?: 'relative' | 'absolute';
      };
    };
    'repo.list': {
      params: Record<string, never>;
      result: { candidates: readonly RepoCandidate[]; activeRepoId: string | null };
    };
    'repo.open': {
      params: { path: string };
      result: RepoOpenResult;
    };
    'repo.close': {
      params: { repoId: string };
      result: Record<string, never>;
    };
    'graph.status': {
      /** `range` present: the review walk's counters, not the panel's. */
      params: { repoId: string; range?: CommitRange };
      result: { loaded: number; remaining: number; exhausted: boolean };
    };
    'graph.loadMore': {
      /**
       * `range` present: pages the review walk, not the panel's. Scope and page size come from
       * stored `kiraSpace.graph.*` settings.
       */
      params: { repoId: string; pages?: number; range?: CommitRange };
      result: { started: boolean };
    };
    'graph.refresh': {
      params: { repoId: string };
      result: { restarted: boolean };
    };
    /**
     * Client detected an unrecoverable graph stream (corrupted chunk). Records one Operations-log
     * entry server-side; writes nothing to git.
     */
    'graph.reportFailure': {
      params: { repoId: string; reason: 'corrupted' };
      result: Record<string, never>;
    };
    /**
     * Called when the review view targets a branch (no `base`) and again per picker override with
     * an explicit `base`.
     */
    'review.resolveBase': {
      params: {
        repoId: string;
        branch: string;
        base?: string;
      };
      result: BaseResolution;
    };
    /**
     * From the panel webview: reveal the sidebar view on this branch. The host pushes
     * `review.target`.
     */
    'review.open': {
      params: { repoId: string; branch: string };
      result: Record<string, never>;
    };
    /**
     * Reviewed lines that left the current content, committed and uncommitted. Captures any pending
     * removal first, then lists undismissed entries. Text cut at 64 KiB.
     */
    'review.removed.list': {
      params: { repoId: string; branch: string; base: string };
      result: { readonly entries: readonly ReviewRemovedEntry[] };
    };
    /** Hides removed entries for good; ids of another branch dismiss nothing. */
    'review.removed.dismiss': {
      params: { repoId: string; branch: string; ids: readonly string[] };
      result: { readonly dismissed: number };
    };
    /**
     * The range's file list: three-dot diff file set joined to stored review records by blob-oid
     * equality, so "changed since review" never spawns a diff.
     */
    'review.files': {
      params: { repoId: string; branch: string; base: string };
      result: {
        readonly branchTip: string;
        readonly mergeBase: string;
        readonly files: readonly ReviewFileEntry[];
      };
    };
    /**
     * One file's delta since last review plus projected reviewed ranges. Delta selection runs in
     * both modes; `mode` decides only which patch becomes `body`.
     */
    'review.fileDiff': {
      params: {
        repoId: string;
        branch: string;
        base: string;
        path: string;
        mode: ReviewDiffMode;
      };
      result: {
        readonly path: string;
        readonly deltaSource: ReviewDeltaSource;
        readonly body: FileDiffBody;
        readonly reviewedRanges: readonly LineRange[];
        readonly lineCount: number;
        readonly reviewedAtSha: string | null;
      };
    };
    /**
     * Marks or unmarks a file, whole or in part. No `base`: a write concerns `(repo, branch,
     * path)`; omitted `ranges` means the whole file.
     */
    'review.mark': {
      params: {
        repoId: string;
        branch: string;
        path: string;
        reviewed: boolean;
        ranges?: readonly LineRange[];
      };
      result: { readonly review: ReviewFileStatus };
    };
    /**
     * Marks or unmarks whole files in one call: one branch-tip resolution, one result per distinct
     * path in first-seen order. Backs a folder checkbox.
     */
    'review.markMany': {
      params: { repoId: string; branch: string; paths: readonly string[]; reviewed: boolean };
      result: {
        readonly results: readonly { readonly path: string; readonly review: ReviewFileStatus }[];
      };
    };
    /**
     * Stored text of `path` as last reviewed, from review.db's compressed snapshot (no git read, so
     * it survives a rewritten tip). `absent`: no record.
     */
    'review.snapshot': {
      params: { repoId: string; branch: string; path: string };
      result: {
        readonly kind: 'none' | 'text' | 'binary' | 'tooLarge' | 'absent';
        readonly text: string | null;
        readonly reviewedAtSha: string | null;
      };
    };
    /**
     * Anchors a new comment to `at`, the revision the caller read. Required: a "tip" default
     * silently mis-anchors. Returns the whole comment.
     */
    'review.comment.add': {
      params: {
        repoId: string;
        branch: string;
        path: string;
        at: string;
        range: LineRange;
        body: string;
        /** Defaults to 'change'. */
        kind?: ReviewCommentKind;
      };
      result: { readonly comment: ReviewComment };
    };
    /** `changed` is false when the id matches nothing. */
    'review.comment.setState': {
      params: { repoId: string; branch: string; id: string; state: ReviewCommentState };
      result: { readonly changed: boolean };
    };
    /** Appends the user's reply, reopens the comment and clears `sentAt`. */
    'review.comment.reply': {
      params: { repoId: string; branch: string; id: string; body: string };
      result: { readonly comment: ReviewComment };
    };
    /**
     * Replaces body and kind; keeps range, anchor, state and replies; clears `sentAt`. `changed` is
     * false when the id matches nothing.
     */
    'review.comment.edit': {
      params: { repoId: string; branch: string; id: string; body: string; kind: ReviewCommentKind };
      result: { readonly changed: boolean };
    };
    /** `at` defaults to the branch tip; the resolved value is echoed back. */
    'review.comment.list': {
      params: { repoId: string; branch: string; at?: string };
      result: { readonly at: string; readonly comments: readonly ReviewComment[] };
    };
    /**
     * Idempotent, scoped: another session's id matches nothing, and an already-deleted row answers
     * `false`.
     */
    'review.comment.remove': {
      params: { repoId: string; branch: string; id: string };
      result: { readonly removed: boolean };
    };
    /**
     * Removes every comment for this (repo, branch) session, nothing else. Returns the removed
     * count.
     */
    'review.comment.clear': {
      params: { repoId: string; branch: string };
      result: { readonly removed: number };
    };
    /**
     * AI-paste plain text from `gitreview.FormatComments`; `""` with no comments. `at` defaults to
     * the branch tip.
     */
    'review.comment.export': {
      params: { repoId: string; branch: string; at?: string };
      result: { readonly at: string; readonly text: string };
    };
    /**
     * Durable half of "back to branch selection": identifiers only, to re-ask `setTarget`/`setBase`
     * on resume; host-side. `session: null` clears it, so a cold boot never resumes a stale point.
     */
    'review.session.save': {
      params: {
        repoId: string;
        session: ReviewSessionSnapshot | null;
      };
      result: Record<string, never>;
    };
    /**
     * Read half: a cold reveal's `repoId` is known only after `repo.list`. Snapshots older than 14
     * days (the `review.db` idle-purge) answer `{session: null}`.
     */
    'review.session.load': {
      params: { repoId: string };
      result: { session: ReviewSessionSnapshot | null };
    };
    'commit.detail': {
      params: { repoId: string; sha: string; parentIndex?: number };
      result: {
        readonly sha: string;
        readonly parents: readonly string[];
        readonly author: CommitIdentity;
        readonly committer: CommitIdentity;
        readonly subject: string;
        /** `%b` without the trailer paragraph; trailers travel structured. */
        readonly body: string;
        readonly trailers: readonly CommitTrailer[];
        readonly signature: { readonly status: SignatureStatus; readonly signer: string };
        /** `%D`, parsed by `parse/log.ts`. */
        readonly decoration: readonly DecorationRef[];
        /** Parent `files` is diffed against; 0 for a non-merge. */
        readonly parentIndex: number;
        readonly files: readonly FileChange[];
      };
    };
    /**
     * One-line status bar query, never a whole-file blame. `sha` is the all-zero sentinel for a
     * line in no commit yet; check it before `revealCommit`.
     */
    'blame.line': {
      params: { repoId: string; path: string; line: number; rev?: string };
      result: {
        readonly sha: string;
        readonly author: string;
        readonly authorTimeSeconds: number;
        readonly summary: string;
      };
    };
    /**
     * Uncommitted-changes strip click-through: every staged/unstaged/untracked change against HEAD
     * (or the empty tree when unborn), in `FileChange` shape. No `sha`, `parents`, `author` or
     * `subject`.
     */
    'working.detail': {
      params: { repoId: string };
      result: { readonly files: readonly FileChange[] };
    };
    /**
     * Opens the working-tree diff for one file; the one path here sending a live on-disk path.
     * `status === 'deleted'` opens no diff.
     */
    'editor.openWorkingDiff': {
      params: {
        repoId: string;
        path: string;
        originalPath?: string;
        status: FileChangeKind;
        pinned?: boolean;
      };
      result: Record<string, never>;
    };
    'commit.fileDiff': {
      params: {
        repoId: string;
        sha: string;
        path: string;
        /** Passed so argv can name both sides (probe P2). */
        originalPath?: string;
        parentIndex?: number;
      };
      result: {
        readonly sha: string;
        readonly parentIndex: number;
        /** Pre-image revision; null for a root commit (diffed against the empty tree). */
        readonly baseSha: string | null;
        readonly change: FileChange;
        readonly body: FileDiffBody;
      };
    };
    /**
     * "Open in editor": hands two blobs to the host's native diff. `fallbackSha` serves the stash
     * tree: `-u` untracked files live only in the third parent, so the handler retries
     * `commit.detail` against it.
     */
    'editor.openDiff': {
      params: {
        repoId: string;
        sha: string;
        path: string;
        originalPath?: string;
        parentIndex?: number;
        pinned?: boolean;
        fallbackSha?: string;
      };
      result: Record<string, never>;
    };
    /**
     * Review sidebar diff, host-side. Both sides are sha-addressed, never a branch name; `branch`
     * marks the right document as that branch's tip, anchoring comments and hunk marks. Cache per
     * URI never invalidated would mis-anchor; a `base` left side would disagree with the three-dot
     * file list.
     */
    'editor.openRangeDiff': {
      params: {
        repoId: string;
        /** The session's branch; marks the right-hand document as its tip. */
        branch: string;
        /** Branch tip commit sha: the right-hand document's revision. */
        branchTip: string;
        /**
         * Left revision: the merge base in `range` mode, the file's `reviewedAtSha` in
         * `sinceReview` mode when changed. A commit sha.
         */
        leftRev: string;
        /** Left side's tab title (`main`, `your last review`). */
        leftLabel: string;
        path: string;
        originalPath?: string;
        status: 'added' | 'deleted' | 'modified' | 'renamed';
        /** Same as `editor.openDiff`'s `pinned`. */
        pinned?: boolean;
      };
      result: Record<string, never>;
    };
    /**
     * "Open all changes": one `commit.detail`, reusing its `DocumentRef` derivation; preview tabs
     * so a bulk open does not pin the strip.
     */
    'editor.openAllChanges': {
      params: { repoId: string; sha: string; parentIndex?: number };
      result: {
        readonly opened: number;
        readonly failed: number;
        readonly mode: 'multiDiff' | 'tabs';
      };
    };
    /**
     * `line` in is 1-based in `rev`'s version of `path`; `line` out is the line revealed, equal
     * except for `liveFile`, where the handler re-maps across commit-to-worktree drift.
     */
    'editor.goToFile': {
      params: { repoId: string; rev: string; path: string; line: number };
      result: GoToFileOutcome;
    };
    /** `label` is for the host's log line only, never the content. */
    'clipboard.write': {
      params: { text: string; label: string };
      result: Record<string, never>;
    };
    'refs.list': {
      params: { repoId: string };
      /**
       * Two spawns: heads+remotes `--sort=-committerdate`, tags `--sort=-v:refname` (version-aware;
       * JS sorts it wrong).
       */
      result: {
        branches: readonly RefRow[];
        remoteBranches: readonly RefRow[];
        tags: readonly RefRow[];
        head: HeadState;
      };
    };
    'status.get': {
      params: { repoId: string };
      result: StatusSummary;
    };
    'preflight.checkout': {
      params: { repoId: string; target: string; mode: 'switch' | 'detach' };
      result: CheckoutPreflight;
    };
    'stash.list': {
      params: { repoId: string };
      /** One spawn: `stash list -z --numstat -M -C --format=…`. */
      result: { entries: readonly StashEntry[] };
    };
    /**
     * Stash file list for the detail pane: tracked and, with `-u`, untracked, from one `stash show
     * --numstat/--name-status -z -u -M -C` pair.
     */
    'stash.show': {
      params: { repoId: string; sha: string };
      result: { sha: string; changes: readonly FileChange[] };
    };
    'preflight.stashBranch': {
      params: { repoId: string; sha: string; branch: string };
      result: StashBranchPreflight;
    };
    'op.run': {
      params: { repoId: string; op: OpRequest };
      result: OpResult;
    };
    'remote.pullPreflight': {
      params: { repoId: string; branch: string };
      result: PullPreflight;
    };
    'remote.pushPreflight': {
      params: { repoId: string; branch: string; remote: string };
      result: PushPreflight;
    };
    /**
     * One key for all five `RemoteOpKind`s, never via `op.run`: a remote op is killable/streaming
     * and reuses the write queue's `busy` flag.
     */
    'remote.run': {
      params: RemoteOpParams;
      result: RemoteOpResult;
    };
    /**
     * No-op if the named op already finished or never ran. A second concurrent op is rejected with
     * `OperationInProgress`, not queued.
     */
    'remote.cancel': {
      params: { repoId: string };
      /**
       * false when nothing was cancellable (finished, never running, past its killable phase);
       * never an error: a cancel racing a finished op is ordinary.
       */
      result: { readonly cancelled: boolean };
    };
    /**
     * One request, one cancellable read: the caller's `AbortSignal` supersedes it. Refs/Both
     * resolve client-side against `RefsState`; this request is commits-only.
     */
    'search.run': {
      params: { repoId: string; query: SearchQueryParams; limit?: number };
      result: SearchRunResult;
    };
    /** Blob at `<rev>:<path>` for read-only text documents. Text only: a binary blob is refused. */
    'file.read': {
      params: { repoId: string; rev: string; path: string };
      result:
        | { readonly kind: 'found'; readonly content: string }
        | { readonly kind: 'missing' }
        | { readonly kind: 'binary' }
        | { readonly kind: 'tooLarge'; readonly bytes: number; readonly limitBytes: number };
    };
    /**
     * Decision procedure minus what only the editor host can do: the host maps `line` through
     * `hunks` with `mapLineAcrossDiff` and reveals.
     */
    'file.goToTarget': {
      params: { repoId: string; rev: string; path: string };
      result:
        | {
            readonly kind: 'live';
            readonly absPath: string;
            /**
             * `null`: do not re-map (identical file, path git cannot see, over the patch cap, or
             * failed spawn). Declining is never an error.
             */
            readonly hunks: readonly DiffHunk[] | null;
          }
        | { readonly kind: 'historical'; readonly rev: string; readonly path: string }
        | {
            readonly kind: 'unavailable';
            readonly reason: 'notInRevision' | 'binary' | 'tooLarge';
          };
    };
    'repoSettings.get': {
      params: { repoId: string };
      result: RepoSettingsSnapshot;
    };
    /**
     * Writes only the patched leaves and returns the snapshot ("patch, don't replace"); also
     * triggers `repoSettings.changed` to every connected client.
     */
    'repoSettings.set': {
      params: { repoId: string; patch: RepoSettingsPatch };
      result: RepoSettingsSnapshot;
    };
    /**
     * Per-commit PR lookup for the graph indicator and detail pane selection
     * (`ChangeRequestState.select`'s 300ms-debounced request). Go-served.
     */
    'commit.resolveChangeRequests': {
      params: { repoId: string; sha: string };
      result: ChangeRequestLookup;
    };
    /**
     * Per-branch PR lookup for the branch-tip badge and the reaper's eager purge; `state=all`
     * server-side, so it can report a PR since closed or merged.
     */
    'branch.resolveChangeRequest': {
      params: { repoId: string; branch: string };
      result: ChangeRequestLookup;
    };
    /**
     * Persisted index: every branch's change requests in one SQLite read, answering before any host
     * call. Same-repo heads only. Go-served.
     */
    'branch.changeRequestIndex': {
      params: { repoId: string };
      result: ChangeRequestIndex;
    };
    /**
     * Syncs the index now (within the server's min gap and rate limit). `focused: false` only
     * records a window blur; `wait` blocks until the run ends.
     */
    'branch.syncChangeRequests': {
      params: { repoId: string; focused?: boolean; wait?: boolean };
      result: Record<string, never>;
    };
    /**
     * Server-composed: the renderer names a PR by number, never a URL. `null` when the host is off
     * or no provider matches the remote. Go-served.
     */
    'changeRequest.browserUrl': {
      params: { repoId: string; number: number };
      result: { readonly url: string } | { readonly url: null };
    };
    'changeRequest.reviewState': {
      params: {
        repoId: string;
        branch: string;
        /** > 0: the known change request; skips the branch lookup. */
        number?: number;
      };
      result: ChangeRequestReviewState;
    };
    /** Submits a review on the host, applied to `headSha`. Go-served. */
    'changeRequest.submitReview': {
      params: {
        repoId: string;
        number: number;
        event: ChangeRequestReviewEvent;
        body: string;
        headSha: string;
      };
      result: ChangeRequestPostResult;
    };
    'changeRequest.comment': {
      params: { repoId: string; number: number; body: string };
      result: ChangeRequestPostResult;
    };
    /**
     * Comments on lines at the change request's head. `headSha` is the commit the line numbers
     * refer to; the server refuses with `headMoved` if the host head differs.
     */
    'changeRequest.lineComment': {
      params: {
        repoId: string;
        number: number;
        path: string;
        range: LineRange;
        headSha: string;
        body: string;
      };
      result: ChangeRequestLineCommentResult;
    };
    /**
     * Provider for a repository's change-request calls under its `kiraSpace.gitHost.provider`;
     * `host: null` when the setting is `off` or no provider matches the origin.
     */
    'gitHost.info': {
      params: { repoId: string };
      result: { readonly host: GitHostInfo | null };
    };
    'gitHost.providers': {
      params: Record<string, never>;
      result: { readonly providers: readonly GitHostInfo[] };
    };
    /**
     * Host-answered: requests `changeRequest.browserUrl` and hands the URL to the host's
     * browser-open path.
     */
    'changeRequest.openExternal': {
      params: { repoId: string; number: number };
      result: Record<string, never>;
    };
    /**
     * Opens a URL `linkify.ts` found in a commit message in the OS browser. Not server-composed:
     * the URL is untrusted; each host refuses anything but well-formed http(s).
     */
    'link.openExternal': {
      params: { url: string };
      result: Record<string, never>;
    };
    /** Never cached. */
    'worktree.list': {
      params: { repoId: string };
      result: { readonly worktrees: readonly WorktreeEntry[] };
    };
    'preflight.worktreeAdd': {
      params: {
        repoId: string;
        path: string;
        mode: 'existingBranch' | 'newBranch' | 'detach';
        branch?: string;
        startPoint?: string;
      };
      result: WorktreeAddPreflight;
    };
    'preflight.worktreeRemove': {
      params: { repoId: string; path: string };
      result: WorktreeRemovePreflight;
    };
    /**
     * Reveal a review commit in the graph (no `command:` handler exists in a Wails WebView). The
     * desktop emits `revealCommit` onto the pinned graph tab; `revealed: false` means no such
     * repository or pinned tab.
     */
    'graph.revealCommit': {
      params: { repoId: string; sha: string };
      result: { readonly revealed: boolean };
    };
  };
  events: {
    'repo.changed': {
      repoId: string;
      kind: 'refsChanged' | 'worktreeChanged' | 'changeRequestsChanged';
    };
    /**
     * Fanned out to every connected client when `repoSettings.set` succeeds anywhere; each viewer
     * decides relevance.
     */
    'repoSettings.changed': { repoId: string; settings: RepoSettingsSnapshot };
    'autoFetch.changed': { repoId: string; autoFetch: AutoFetchStatus | null };
    /** Host to the review view only. */
    'review.target': { repoId: string; branch: string };
    /** Throttled to 100ms; live progress for the in-flight `remote.run`. */
    'remote.progress': RemoteProgress;
    /**
     * Host to the webview the action targets: the graph panel for mutating ops, the review sidebar
     * for 'toggleFileReviewed'.
     */
    'ui.action': {
      readonly action: UiActionKind;
      /**
       * Only for actions naming a commit ('revealCommit'). Host to webview only; the Go server
       * neither emits nor parses ui.action.
       */
      readonly target?: { readonly repoId: string; readonly sha: string };
    };
  };
  streams: {
    'graph.stream': {
      params: {
        repoId: string;
        /**
         * Honored with `range` present or absent: the server reuses the walk and row cache across
         * `graph.stream` calls for one range spec.
         */
        resumeThroughRow?: number;
        /**
         * Present: walk `<base>..<branch>` instead of the `graph.scope` rev set, against a separate
         * review walk. Same chunk shape.
         */
        range?: CommitRange;
      };
      chunk: {
        readonly repoId: string;
        readonly seq: number;
        /** Absolute row indices. */
        readonly from: number;
        readonly to: number;
        readonly source: 'git' | 'cache';
        readonly remaining: number;
        readonly exhausted: boolean;
        readonly commits: PackedCommitChunk;
      };
    };
  };
};

export type RequestKey = keyof Contract['requests'];
export type EventKey = keyof Contract['events'];
export type StreamKey = keyof Contract['streams'];

export type ParamsOf<K extends RequestKey> = Contract['requests'][K]['params'];
export type ResultOf<K extends RequestKey> = Contract['requests'][K]['result'];
export type EventPayload<K extends EventKey> = Contract['events'][K];
export type StreamParamsOf<K extends StreamKey> = Contract['streams'][K]['params'];
export type StreamChunkOf<K extends StreamKey> = Contract['streams'][K]['chunk'];
