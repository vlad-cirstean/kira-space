/**
 * Type map every transport (real or mock) and the UI client are checked against; each entry has a
 * producer and a consumer.
 *
 * `core` and `ipc` depend on nothing, so wire shapes below are structural copies of `@kira/git-core`
 * types, not imports. `tests/unit/ipc/wireConformance.spec.ts` asserts assignability both ways.
 */

// Structural copies of core's wire-relevant types — kept honest by wireConformance.spec.ts.

export type HeadState =
  | { readonly kind: 'branch'; readonly name: string }
  | { readonly kind: 'detached'; readonly sha: string }
  | { readonly kind: 'unborn'; readonly name: string };

/** Durable review-session snapshot: identifiers only, never commit/diff data. Shared by save and load. */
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
  /** P9 W6: whether stash entries appear as nodes in the commit graph (OQ5 default: true). */
  readonly 'kiraSpace.stash.showInGraph': boolean;
  /** P9 W6: the Stash dialog's "include untracked files" checkbox default. */
  readonly 'kiraSpace.stash.includeUntracked': boolean;
  /** P7 W7/D43: Branch review's own candidate base branches. */
  readonly 'kiraSpace.review.baseCandidates': readonly string[];
  readonly 'kiraSpace.pull.strategy': 'auto' | 'ff-only' | 'merge' | 'rebase';
  /** Git host supplying change-request status: `auto` (detect from origin, default), `off` (no host
   *  call; lookups answer `{kind:'disabled'}`) or a provider id. Unknown id behaves as `auto`. */
  readonly 'kiraSpace.gitHost.provider': string;
  /** Worktree prepare script: one command-line string, never a path or argv. Empty disables the
   *  feature: no spawn, no shell. Read only from this table (`source: 'repo'`), never from
   *  `.git/config`, a tracked file or any repo-carried convention. Written only by Kira Space:
   *  `RepoSettingsPatch` omits it and `repoSettings.set` refuses it with `E_READ_ONLY`. */
  readonly 'kiraSpace.worktree.prepareScript': string;
  /** Pure UX — pre-fills `WorktreeDialog`'s own path field. Empty means no suggestion
   *  beyond the dialog's own basename default. Never a security boundary. */
  readonly 'kiraSpace.worktree.basePath': string;
  /** Whether a blocked checkout is re-issued with `autoStash: true` instead of opening the dialog.
   *  Client-side only: the server never reads it, so a stale value can only show the dialog, never
   *  write unexpectedly. Default true. */
  readonly 'kiraSpace.checkout.autoStash': boolean;
}

/** G18: `RepoSettingsSnapshot`'s own `.partial()` shape — `repoSettings.set`'s request, every leaf
 *  optional so the dialog patches only the field the user actually changed. */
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

/** A commit's author or committer identity — structural copy of `core`'s own, needed
 *  because `commit.detail`'s result embeds it directly (P5 W4). */
export interface CommitIdentity {
  readonly name: string;
  readonly email: string;
  readonly timestamp: number; // unix seconds
}

/** Diff model: structural copies of `core/src/model/diff.ts` and the `FileChange`/`SignatureStatus`
 *  parts of `core/src/model/commit.ts`. */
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
  /** Set for `renamed`/`copied` only — and load-bearing: a per-file diff of a rename must
   *  name both paths in its pathspec or git renders it as a whole-file add (probe P2). */
  readonly originalPath: string | undefined;
  readonly similarity: number | undefined;
}

/** `%G?`'s raw signature-verification code: good, bad, unknown key, expired, etc. */
export type SignatureStatus = 'G' | 'B' | 'U' | 'X' | 'Y' | 'R' | 'E' | 'N';

export type DiffLineKind = 'context' | 'add' | 'del';

export interface DiffLine {
  readonly kind: DiffLineKind;
  /** Without the leading marker character. */
  readonly text: string;
  readonly oldLine: number | undefined;
  readonly newLine: number | undefined;
  /** git's `\ No newline at end of file`, attached to the line it followed. */
  readonly noNewlineAtEof: boolean;
}

export interface DiffHunk {
  readonly oldStart: number;
  readonly oldLines: number;
  readonly newStart: number;
  readonly newLines: number;
  /** Whatever git put after the closing `@@` — rendered in the hunk header row. */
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

/** D14a's "Go to file" outcome — wire-only, produced entirely by `rpcHandlers.ts`'s
 *  `editor.goToFile` handler, so it has no `core` counterpart to keep in step with. */
export type GoToFileOutcome =
  | { readonly kind: 'liveFile'; readonly path: string; readonly line: number }
  | {
      readonly kind: 'virtualBlob';
      readonly path: string;
      readonly rev: string;
      readonly line: number;
    }
  | { readonly kind: 'unavailable'; readonly reason: 'notInRevision' | 'binary' | 'tooLarge' };

/** Wire shape for a slice of `CommitStore` rows: the packed, transferable form that
 *  `CommitStore.packSlice`/`appendPacked` produce and consume. Payload of `GraphChunk.commits`. */
export interface PackedCommitChunk {
  readonly from: number;
  readonly to: number;
  readonly shaWidthBytes: number;
  /** `(to - from) * shaWidthBytes` bytes, binary. */
  readonly shas: ArrayBuffer;
  /** `Uint32Array`, `(to - from) + 1` entries, chunk-relative CSR offsets. */
  readonly parentOffsets: ArrayBuffer;
  /** Binary shas in CSR order — parents travel as shas, not row indices. */
  readonly parentShas: ArrayBuffer;
  /** `Uint32Array`, 4 per row (authorName, authorEmail, committerName, committerEmail), into
   *  `dictionary`. */
  readonly identityIds: ArrayBuffer;
  /** `Uint32Array`, 2 per row (authorTime, committerTime). */
  readonly times: ArrayBuffer;
  readonly subjectBytes: ArrayBuffer;
  readonly subjectOffsets: ArrayBuffer;
  /** The first dictionary id this chunk's `dictionary` array defines — the receiver's interner
   *  must be at exactly this size, or the chunk is out of order. */
  readonly dictionaryBase: number;
  /** Only the strings interned since `dictionaryBase` — a delta, not the whole dictionary. */
  readonly dictionary: readonly string[];
  readonly decorations: readonly (readonly [row: number, refs: readonly DecorationRef[]])[];
}

// Refs, status, pre-flight and operations: structural copies of `packages/core`'s `model/ref.ts`,
// `model/operation.ts`, `model/status.ts`, `preflight/types.ts`.

export type RefKind = 'branch' | 'remoteBranch' | 'tag';

export interface RefTrack {
  readonly ahead: number;
  readonly behind: number;
}

/** Tagger identity and subject of an *annotated* tag; `undefined` for a lightweight one (its
 *  `%(contents:subject)` is the pointed-at commit's subject and would read as a fake annotation). */
export interface TagAnnotation {
  readonly tagger: string;
  readonly date: number; // unix seconds
  readonly subject: string;
  /** `docs/plans/P11.md` W4/probe 7: the tag message's full body, from `%(contents:body)` —
   *  populated only by the tags-only scope's spawn. */
  readonly body: string;
}

export interface RefRow {
  readonly refname: string; // refs/heads/main
  readonly kind: RefKind;
  readonly shortName: string; // main, origin/main, v1.2.0
  /** For an annotated tag: the TAG OBJECT's sha. */
  readonly objectId: string;
  readonly peeledObjectId: string | undefined; // %(*objectname); annotated tags only
  readonly upstream: string | undefined;
  readonly track: RefTrack | 'gone' | undefined;
  readonly committerDate: number;
  readonly isHead: boolean;
  /** Absolute path of the worktree holding this branch when it is not this session's own;
   *  `undefined` otherwise. `%(worktreepath)` is set for both, so the service subtracts its toplevel. */
  readonly checkedOutIn: string | undefined;
  /** Present iff this is an annotated tag. */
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
  /** MERGE_HEAD / CHERRY_PICK_HEAD / REVERT_HEAD, or rebase's `onto`. */
  readonly otherSha: string | undefined;
  /** rebase only: `rebase-merge/head-name`, e.g. `refs/heads/side`. */
  readonly headName: string | undefined;
  readonly conflictedPaths: readonly string[];
  /** True only where `git <op> --continue` exists — false only for bisect (nothing to continue)
   *  and unmergedOnly (no state file to advance). */
  readonly canContinue: boolean;
  readonly canAbort: boolean;
  /** `.git/sequencer/` present: a multi-commit revert or cherry-pick mid-run, where --abort is
   *  what delivers §7.10's all-or-nothing. */
  readonly isSequence: boolean;
  /** Continue is *enabled* only when this is 0. Kept separate from
   *  `conflictedPaths.length` so a host that caps the path list cannot accidentally enable it. */
  readonly unmergedCount: number;
  /** True for `cherryPick`, `revert` and `rebase`: git offers `--skip` for each. */
  readonly canSkip: boolean;
}

/** Set only while background auto-fetch is stopped by a permanent failure (auth, missing remote,
 *  unknown); a successful explicit fetch or pull clears it. `message` is the first stderr line. */
export interface AutoFetchStatus {
  readonly state: 'stopped';
  readonly kind: OpErrorKind;
  readonly message: string;
  /** ISO timestamp of the stop. */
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
  /** Bounded (W8's 200-entry display cap). §7.5 requires naming the exact files; it does not
   *  require naming ten thousand of them. `dirtyTruncated` says the list was cut. */
  readonly dirtyPaths: readonly string[];
  readonly dirtyTruncated: boolean;
  readonly inProgress: InProgressOperation | null;
  /** `null` while auto-fetch runs, is paused or was never armed. */
  readonly autoFetch: AutoFetchStatus | null;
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
  readonly blockers: readonly CheckoutBlocker[];
  /** "clean" = nothing local at all. "cleanCarry" = §7.5's carry case; still no prompt, but the
   *  confirmation copy differs and the UI announces what carried. */
  readonly verdict: 'clean' | 'cleanCarry' | 'blocked';
  /** Routes the UI may offer for a `blocked` verdict. `"discard"` (absent when an untracked block is
   *  present), `"stashAndCarry"`, `"autoStash"` (whole-tree `stash push [-u]` tagged with the current
   *  branch, never popped; offered for either dirty-blocker kind) and `"detachHere"` (offered on a
   *  `worktreeConflict` blocker for a `switch` to a branch/remote-branch target). */
  readonly routes: readonly ('discard' | 'stashAndCarry' | 'autoStash' | 'detachHere')[];
}

// Stash. Structural copies of `@kira/git-core`'s own; `RefKind` stays
// untouched — a stash is its own request, never part of `refs.list`.

export interface StashEntry {
  /** The entry's own `stash@{N}` position. */
  readonly index: number;
  readonly sha: string;
  readonly baseSha: string;
  /** `baseSha`'s own commit subject — see `@kira/git-core`'s own `StashEntry.baseSubject`
   *  doc comment (P9 W14). */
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
  /** The `checkout -b <name> <stash>^` half. No pop prediction exists: the branch starts at the
   *  stash's own base, so the apply is clean by construction. */
  readonly checkout: CheckoutPreflight;
  readonly verdict: 'clean' | 'invalidName' | 'blocked';
}

// Worktree support. No upstream to structurally copy from — these are the original design, ported
// to `@kira/git-core`'s `preflight/worktree.ts` verbatim so the two sides never drift.

/** `worktree.list` entry: a direct read of `git worktree list --porcelain -z`, crossed with this
 *  session's identity (`isCurrent`) and every other connection's (`openElsewhere`). Never cached: the
 *  watcher's `commonDir/worktrees` blind spot would make a cache visibly stale. */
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

/** `preflight.worktreeAdd` blockers, in the order the Go classifier reports them. All applicable
 *  blockers are reported; an earlier one never suppresses a later one. */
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

/** `preflight.worktreeAdd` notes: informational, never gate `verdict`. `pathInsideRepo` is legal in
 *  git, so refusing it would override the user. */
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
  /** `["detachHere"]` iff `branchCheckedOutElsewhere` is the sole blocker. Only offered (a dialog
   *  button), never taken automatically: `worktree add` has no "never blocks" promise to keep. */
  readonly routes: readonly 'detachHere'[];
}

/** `preflight.worktreeRemove` blockers. `notAWorktree` is also the security check that stops a
 *  destructive command against a caller-supplied path; it is checked and reported first.
 *  `mainWorktree`/`currentWorktree` and `openInAnotherWindow` have no force route. `locked` has none
 *  either: git needs a second `-f` to override a lock, which this app never sends. */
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
  /** Fingerprint of the uncommitted set (paths, statuses, size, mtime), set only when
   *  `requiresTypedConfirmation` is true. The discard button echoes it as `op.run`'s `confirmToken`; the
   *  server re-derives it from a fresh status read and refuses a mismatch. */
  readonly confirmToken: string | undefined;
  readonly routes: readonly 'force'[];
  readonly verdict: 'clean' | 'dirty' | 'blocked';
}

// Remote-op vocabulary and pull/push pre-flight: structural copies of `@kira/git-core`'s own.

export type PullStrategy = 'ff-only' | 'merge' | 'rebase';

/** Where a resolved pull strategy came from, so the UI can say so before running it. */
export type PullStrategySource =
  | 'explicit' // the user picked it for this invocation
  | 'setting' // kiraSpace.pull.strategy
  | 'branchConfig' // branch.<name>.rebase
  | 'pullConfig' // pull.rebase / pull.ff
  | 'default'; // kira-space's own ff-only fallback

/** Which remote operation `remote.run` is being asked to perform. One key, five kinds — see
 *  `docs/plans/P8.md`'s D51 for why this is not a fifth arm of `op.run`'s union. */
export type RemoteOpKind = 'fetch' | 'push' | 'pull' | 'forcePush' | 'deleteRemoteBranch';

/** One ref an operation moved, for the UI's "what happened" summary. */
export interface RefUpdate {
  readonly ref: string;
  readonly from: string | null; // null = created
  readonly to: string | null; // null = deleted
  readonly forced: boolean;
}

/** P9's autostash seam, empty at P8 — mirrors `CheckoutPreflight.routes`'s own precedent. */
export type PullRoute = 'stashAndCarry';

export type PullBlocker = 'dirtyNonFastForward';

export interface PullPreflight {
  readonly strategy: PullStrategy;
  readonly source: PullStrategySource;
  /** True only when `strategy` is `rebase`, `source` is `branchConfig` or `pullConfig`, and the
   *  winning key holds `merges`/`m`. */
  readonly rebaseMerges: boolean;
  readonly upstream: string | null;
  readonly ahead: number;
  readonly behind: number;
  readonly dirty: boolean;
  /** Empty at P8 — see `PullRoute`'s own doc comment. */
  readonly routes: readonly PullRoute[];
  readonly blockers: readonly PullBlocker[];
}

export interface PushPreflight {
  readonly upstream: string | null;
  readonly wouldSetUpstream: boolean;
  readonly ahead: number;
  readonly behind: number;
  /** Remote-tracking sha the lease is checked against, shown in the dialog. `null` when the
   *  remote-tracking ref does not exist yet. */
  readonly remoteTip: string | null;
  /** The matched protected pattern, or `null` — never a bare boolean. */
  readonly protectedBy: string | null;
  readonly fastForward: boolean;
  /** Branch a force-push lands on: the resolved upstream remote branch, which can differ from the
   *  local branch. `ForcePushDialog.vue` gates its typed confirmation on this name to match the
   *  server's `ConfirmToken` check. */
  readonly resolvedBranch: string;
}

/** `remote.run` params: one request key for all five `RemoteOpKind`s. `confirmToken` is present only
 *  for a protected-branch force-push/delete: the typed branch name, checked server-side against the
 *  server-owned `protectedBranches` setting, never trusted from the UI alone. */
export interface RemoteOpParams {
  readonly repoId: string;
  readonly kind: RemoteOpKind;
  readonly remote: string;
  readonly branch: string | undefined;
  readonly setUpstream: boolean;
  readonly prune: boolean;
  readonly pruneTags: boolean;
  readonly strategy: PullStrategy | undefined;
  /** `pull` + `strategy: "rebase"` only. `true` runs `git rebase --rebase-merges`; `false`/
   *  `undefined` runs a plain, linearizing `git rebase`. `undefined` for every other kind. */
  readonly rebaseMerges: boolean | undefined;
  /** `forcePush` only: the `PushPreflight.remoteTip` the dialog showed, or null for "nothing to
   *  overwrite". The server re-reads the remote-tracking ref just before spawning and fails with
   *  `LeaseViolation` on a mismatch: a background auto-fetch can satisfy git's own lease between
   *  dialog-open and spawn while the dialog still shows a stale tip. */
  readonly expectedRemoteTip: string | null | undefined;
  /** forcePush only: true selects plain --force; false/undefined selects the default
   *  lease-based --force-with-lease --force-if-includes. undefined for every other kind. */
  readonly plainForce: boolean | undefined;
  readonly confirmToken: string | undefined;
}

export interface RemoteOpResult {
  readonly ok: boolean;
  readonly error:
    | {
        readonly kind: OpErrorKind;
        readonly message: string;
        /** HookRejected only: the hook's own remote:-prefixed output, prefix stripped. undefined
         *  for every other kind, and for a HookRejected with no such lines. */
        readonly remoteMessage: string | undefined;
      }
    | undefined;
  readonly updates: readonly RefUpdate[];
  readonly head: HeadState;
  readonly inProgress: InProgressOperation | null;
}

/** `remote.progress`'s event payload — one op's live stderr, parsed (`git/src/progress.ts`). */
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
      /** §7.5's "discard" route: `git switch --discard-changes`. Cannot clear an untracked
       *  block (probe P9) — the UI never offers it for one. */
      readonly discardLocalChanges: boolean;
      /** Prepend a whole-tree `stash push [-u]` tagged with the current branch so a dirty tree cannot
       *  block the switch. Never popped back; cross-branch apply is the recovery path. Mutually
       *  exclusive with `discardLocalChanges`: the server refuses both. */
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
      /** Present ⇒ annotated (`-a -m`). Absent ⇒ lightweight. On `force`, an annotated tag MUST
       *  re-supply this or `-f` downgrades it to lightweight (probe P3). */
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
  /** `apply` accepts a raw sha, so this addresses by sha and needs no index guard. */
  | { readonly kind: 'stashApply'; readonly sha: string; readonly restoreIndex: boolean }
  /** `pop` REFUSES a raw sha, so the argv must use `stash@{index}` and the service verifies
   *  `rev-parse stash@{index} === sha` immediately before writing. */
  | {
      readonly kind: 'stashPop';
      readonly sha: string;
      readonly index: number;
      readonly restoreIndex: boolean;
    }
  | { readonly kind: 'stashDrop'; readonly sha: string; readonly index: number }
  /** Addressed by `stash@{index}`: given a raw sha, `stash branch` applies but silently never
   *  drops. */
  | {
      readonly kind: 'stashBranch';
      readonly branch: string;
      readonly sha: string;
      readonly index: number;
    }
  /** Three creation modes, always with an explicit commit-ish (bare `worktree add <path>` silently
   *  names a branch after the basename). `existingBranch` needs `branch`; `newBranch` needs both;
   *  `detach` needs `startPoint`. No `force`: its only use (a branch checked out elsewhere) is the
   *  hazard `branchCheckedOutElsewhere` prevents. */
  | {
      readonly kind: 'worktreeAdd';
      readonly path: string;
      readonly mode: 'existingBranch' | 'newBranch' | 'detach';
      readonly branch: string | undefined;
      readonly startPoint: string | undefined;
    }
  /** `force`/`confirmToken` are re-derived and re-checked host-side just before the write, never
   *  trusted from the client: `force` becomes true only when the server's fresh preflight verdict is
   *  `"dirty"`, and `confirmToken` must equal that preflight's fingerprint. */
  | {
      readonly kind: 'worktreeRemove';
      readonly path: string;
      readonly force: boolean;
      readonly confirmToken: string | undefined;
    };

/** Every `WireError.code` the git RPC emits: Go (`internal/ipcerr`, `gitrpc` `mapGitError`,
 *  `graphplane`) and this package's server. `E_GIT_*` is `gitclient`'s error kind in
 *  SCREAMING_SNAKE_CASE; a locally thrown JS error crosses as its class name. Keep in step with
 *  `apps/kira-space/internal/gitrpc/contract.go`. */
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
  /** P8: `git`'s own `(stale info)` — the bare `--force-with-lease` lease was violated because
   *  the remote moved and we never fetched it. Probe 1, rows 1-2. */
  | 'LeaseViolation'
  /** `--force-if-includes` caught a remote move that was fetched but not integrated. Distinct from
   *  `LeaseViolation`: the remedies differ (fetch-and-look vs. already saw it). */
  | 'RemoteRefUpdated'
  /** P8: a transport-level failure (`Could not resolve host`, `Connection refused/timed out`) —
   *  never git's own decision, always the network. */
  | 'NetworkFailed'
  /** P8: the remote itself does not exist (`Repository not found`, "does not appear to be a
   *  git repository"). */
  | 'RemoteNotFound'
  /** P8: neither git says this nor could it — the confirmation token `remote.run` requires for
   *  a protected-branch force-push/delete was absent or did not match. */
  | 'ProtectedBranch'
  /** P8: a remote op was cancelled mid-flight — never a git-reported failure either. */
  | 'Cancelled'
  /** A pop/apply merged with conflicts. Not detected from stderr (a conflicting pop writes stdout
   *  only): classified from `exitCode !== 0` plus a status read-back finding unmerged paths. The
   *  stash is always kept. */
  | 'StashConflict'
  /** `apply --index`/`pop --index` onto an already-conflicted index (`error: conflicts in index.`).
   *  Distinct from `StashConflict`: retry with `restoreIndex: false`. */
  | 'StashIndexConflict'
  /** Untracked files block restoring the stash's untracked half: the one non-atomic failure; the
   *  tracked half is already applied and the stash kept. */
  | 'StashUntrackedCollision'
  /** The typed confirmation a destructive `worktreeRemove` requires was absent or did not match,
   *  re-checked host-side. */
  | 'ConfirmationRequired'
  /** `fatal: cannot remove a locked working tree`. Distinct from `LockHeld` (another git process
   *  holds index.lock; wait/retry): the remedy is to unlock the worktree. */
  | 'WorktreeLocked'
  /** The pull integrate phase (merge/rebase) re-checks HEAD is still the branch the pull started
   *  for: a fetch can take long enough for another window to check out a different branch. */
  | 'BranchChanged'
  | 'Unknown';

export interface OpResult {
  readonly ok: boolean;
  readonly error: { readonly kind: OpErrorKind; readonly message: string } | undefined;
  /** Read back after the op, success or failure — the reconcile step, closing the window before
   *  the watcher's debounce. */
  readonly head: HeadState;
  readonly inProgress: InProgressOperation | null;
}

// Discriminated unions the UI renders explicitly rather than infers.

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

// The Go server's real `app.init` result — `ResultOf<'app.init'>` is the client-visible shape,
// which drops `serverVersion`. Mirrors internal/gitrpc/wire.go's AppInitResult field for field.
export interface ServerAppInitResult {
  readonly serverVersion: string;
  readonly git: GitStatus;
  /** Kira Space's app-wide `appearance.dateFormat`. */
  readonly dateFormat: 'relative' | 'absolute';
}

// Change-request links — a structural copy of internal/githost.Status/ChangeRequest, kept honest
// by hand (this repo carries no wireConformance.spec.ts — see the commit message for why).

/** Actionability of a code host: "ok" = client installed, authenticated and answered; "notFound" =
 *  unusable; "unauthenticated" = works but host does not know the user; "forbidden" = host knows
 *  the user and refused or could not answer (rate limit, SSO, scope, 404, 5xx; `reason` says which). */
export interface HostStatus {
  readonly kind: 'ok' | 'notFound' | 'unauthenticated' | 'forbidden';
  readonly path?: string;
  readonly version?: string;
  readonly host?: string;
  readonly account?: string;
  readonly reason?: string;
}

/** One change request (pull or merge request). `state` is derived server-side: the host only
 *  reports open or closed, "merged" and "draft" are computed first. */
export interface ChangeRequestRecord {
  readonly number: number;
  readonly title: string;
  /** P79 finding 6: never hand this straight to a host/renderer as a clickable link — go through
   *  `changeRequest.openExternal` instead. */
  readonly url: string;
  readonly state: 'open' | 'draft' | 'merged' | 'closed';
  readonly headRef: string;
  readonly headSha: string;
  readonly baseRef: string;
  /** Unix milliseconds. */
  readonly updatedAt: number;
  /** Set by the persisted index only. */
  readonly draft?: boolean;
  readonly reviewDecision?: 'APPROVED' | 'CHANGES_REQUESTED' | 'REVIEW_REQUIRED';
  readonly checksState?: 'SUCCESS' | 'FAILURE' | 'PENDING' | 'ERROR' | 'EXPECTED';
}

/** One head branch's newest cached change request. */
export interface BranchChangeRequest {
  readonly name: string;
  readonly changeRequest: ChangeRequestRecord;
}

/** `branch.changeRequestIndex` result: the persisted index, served from SQLite. `complete` means all
 *  change requests were ingested, so an unlisted branch has none. Only branches in refs, plus open
 *  requests. */
export interface ChangeRequestIndex {
  readonly complete: boolean;
  /** Last sync, Unix milliseconds; 0 when never synced. */
  readonly syncedAt: number;
  readonly branches: readonly BranchChangeRequest[];
}

/** Shared result of `commit.resolveChangeRequests`/`branch.resolveChangeRequest`. `"disabled"` covers
 *  provider `off` and no remote on a known code host; the UI renders nothing for either. */
/** What the UI needs to name one code host provider (`githost.Info`). */
export interface GitHostInfo {
  readonly id: string;
  /** "GitHub". */
  readonly label: string;
  /** "Pull request" — sentence start. */
  readonly changeRequest: string;
  /** "pull request" — mid-sentence. */
  readonly changeRequestNoun: string;
  /** "PR". */
  readonly changeRequestShort: string;
  /** "GitHub CLI (gh)"; empty when the host needs no CLI. */
  readonly cli: string;
}

export type ChangeRequestLookup =
  | { readonly kind: 'ok'; readonly changeRequests: readonly ChangeRequestRecord[] }
  | { readonly kind: 'disabled' }
  | { readonly kind: 'unavailable'; readonly status: HostStatus };

export type ChangeRequestReviewEvent = 'approve' | 'comment' | 'requestChanges';

/** changeRequest.reviewState's result. `disabled`: host off, no provider, or one that cannot review.
 *  `none`: the branch has no change request. */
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
      /** The local branch tip; '' when the branch is gone. */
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

/** changeRequest.lineComment's result. `headMoved`: the host head is not `headSha`; nothing posted. */
export type ChangeRequestLineCommentResult =
  | ChangeRequestPostResult
  | { readonly kind: 'headMoved'; readonly headSha: string };

export type RepoOpenResult =
  | { readonly kind: 'ok'; readonly repo: RepoSummary }
  | { readonly kind: 'notARepository'; readonly path: string }
  | { readonly kind: 'gitUnavailable'; readonly git: GitStatus };

// Branch review. Structural copies of `core`'s `model/review.ts`, kept honest by
// `tests/unit/ipc/wireConformance.spec.ts` rather than an import.

/** A `<base>..<branch>` two-dot range. Both are short ref names as the UI shows them, never full
 *  refnames or object ids: a sha in `base` would make "how it was resolved" unanswerable. */
export interface CommitRange {
  readonly base: string;
  readonly branch: string;
}

export type BaseResolutionReason =
  /** §6.8 step 1: the branch's upstream, and it names a *different* branch. */
  | 'upstream'
  /** §6.8 step 2: `origin/HEAD`, or the first existing `review.baseCandidates` member. */
  | 'defaultBranch'
  /** The user picked it from the header picker — resolution was skipped entirely. */
  | 'override'
  /** §6.8 step 3: nothing detected. `base` is null and no walk is opened. */
  | 'none';

/** What a `<base>..<branch>` comparison is, decided before the first row paints; it cannot be
 *  inferred from an empty walk. */
export type ReviewRangeState =
  | { readonly kind: 'ready'; readonly commitCount: number }
  /** `rev-list --count` is 0: fully merged, or the branch IS the base. §6.8's "nothing to
   *  review — `<branch>` adds no commits to `<base>`", which the UI renders naming both refs. */
  | { readonly kind: 'empty' }
  /** `merge-base` found nothing: `<base>..<branch>` would list the branch's entire history as
   *  though it were all new. */
  | { readonly kind: 'unrelated' }
  /** No base at all. Only ever paired with `reason: "none"`. */
  | { readonly kind: 'ask' };

/** One entry in the header picker's shortlist: the few branches worth ranking to the top, each with
 *  the reason it is offered. The full list comes from `refs.list`. */
export interface BaseCandidate {
  readonly ref: string;
  readonly kind: RefKind;
  /** Never "override" — a candidate is a thing we detected, not a thing the user chose. */
  readonly reason: Exclude<BaseResolutionReason, 'override' | 'none'>;
}

export interface BaseResolution {
  readonly branch: string;
  /** `null` iff `reason === "none"`. */
  readonly base: string | null;
  readonly reason: BaseResolutionReason;
  readonly range: ReviewRangeState;
  readonly candidates: readonly BaseCandidate[];
}

// Incremental review: review.db's per-file "last reviewed" state, three-tier delta selection and
// partial review ranges.

/** 1-based, inclusive. Always new-side (branch-tip) line numbers on the wire; stored ranges are
 *  projected forward before crossing. */
export interface LineRange {
  readonly start: number;
  readonly end: number;
}

export interface ReviewFileStatus {
  readonly kind: 'none' | 'partial' | 'full';
  /** The branch tip's content for this path differs from the snapshot the state was recorded
   *  against. Always `false` for `'none'`. */
  readonly changedSinceReview: boolean;
  readonly reviewedAt: number | undefined; // unix millis
  readonly reviewedAtSha: string | undefined;
}

/** One block of reviewed lines that left the current content. `range` is in the reviewed
 *  snapshot's line numbers; `null` with `text: null` for a non-text whole-file entry. */
export interface ReviewRemovedEntry {
  readonly id: string;
  readonly origin: 'commit' | 'working';
  readonly path: string;
  readonly reviewedAt: number; // unix millis
  readonly reviewedAtSha: string;
  readonly contentKind: 'text' | 'binary' | 'tooLarge';
  readonly range: LineRange | null;
  readonly text: string | null;
  /** The stored text is longer than `text`. */
  readonly truncated: boolean;
  readonly removedAt: number; // unix millis
}

export interface ReviewFileEntry {
  readonly change: FileChange;
  readonly review: ReviewFileStatus;
}

/** Which mechanism answered "what changed since the snapshot". Reported even in
 *  `mode: "range"`, because it is also what produced `reviewedRanges`' own projection. */
export type ReviewDeltaSource =
  /** Never reviewed — the delta IS the whole range diff. */
  | 'noSnapshot'
  /** Blob-oid equality: nothing changed, no diff ran. */
  | 'unchanged'
  /** The snapshot commit is still an ancestor; an ordinary git diff ran. */
  | 'fast'
  /** History was rewritten; the stored blob was diffed with `diff --no-index`. */
  | 'slow'
  /** Reviewed, but no content was stored and the sha no longer resolves. */
  | 'snapshotUnavailable';

export type ReviewDiffMode = 'range' | 'sinceReview';

// Inline AI review comments. A flat, non-threaded annotation table anchored to the revision the
// reviewer was reading and projected forward on read — no upstream equivalent.

/** How a stored comment's line range relates to the revision it was asked about. */
export type CommentAnchor =
  /** The file is byte-identical to when the comment was written; the lines are current. */
  | 'exact'
  /** The lines moved and were mapped forward through a real diff; the lines are current. */
  | 'projected'
  /** The commented lines no longer exist; `range` is as of `anchorSha`. */
  | 'removed'
  /** History was rewritten and no mapping exists; `range` is as of `anchorSha`. */
  | 'stale'
  /** Written against uncommitted worktree content; `range` is as of that content. */
  | 'uncommitted';

export type ReviewCommentOrigin = 'commit' | 'working';

export interface ReviewComment {
  readonly id: string;
  readonly path: string;
  /** In the requested revision's coordinates for `exact`/`projected`, in `anchorSha`'s own for
   *  `removed`/`stale` — which is what `anchor` is for. */
  readonly range: LineRange;
  readonly body: string;
  readonly anchor: CommentAnchor;
  readonly anchorSha: string;
  readonly createdAt: number; // unix millis
  /** A change request or a question to answer. */
  readonly kind: ReviewCommentKind;
  readonly state: ReviewCommentState;
  /** An agent's answer; '' until one replies. */
  readonly reply: string;
  readonly repliedAt: number | null; // unix millis
  /** Last send to an agent, unix millis. */
  readonly sentAt: number | null;
  /** `working` = written on uncommitted worktree content. */
  readonly origin: ReviewCommentOrigin;
}

export type ReviewCommentKind = 'change' | 'question';
export type ReviewCommentState = 'open' | 'addressed';

// Search: structural copy of `packages/core`'s `search/query.ts`, minus `scope` (the tail scan is
// commits-only; Refs/Both resolve client-side against `RefsState`).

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

/** Enough to render a dropdown row without a second round trip; the scan reads gigabytes of
 *  records and only these capped hits cross the wire. */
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
      /** Walk order, capped at `limit`. */
      readonly hits: readonly CommitSearchHit[];
      /** EXACT, counted over every commit scanned — not `hits.length`. */
      readonly total: number;
      readonly truncated: boolean;
      readonly scanned: number;
      /** `false` ⇒ the host-side time box fired before git's own end (hard part 4). */
      readonly complete: boolean;
    }
  /** Never thrown. Go's regexp2 rejected a pattern the client compiled (or a raw client's bad
   *  pattern). The loaded-commit half is unaffected; only the unwalked tail is missing. */
  | { readonly kind: 'invalidPattern'; readonly message: string };

/** The host's route into a mounted git-ui: every mutating command that is not a host-side
 *  implementation of `OpsState` funnels through this event. */
export type UiActionKind =
  /** Host -> the Comments pane, emitted after an editor-side comment add/delete so
   *  the sidebar's list updates without the user switching panes. */
  | 'refreshReviewComments'
  /** "Open in graph" from the review diff toolbar — reveals and selects a commit named
   *  by `ui.action`'s optional `target`. Host -> webview only. */
  | 'revealCommit';

// The contract.

export type Contract = {
  requests: {
    'app.init': {
      params: Record<string, never>;
      result: {
        git: GitStatus;
        /** Kira Space's app-wide date format; the UI falls back to its own persisted preference
         *  when absent. */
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
      /** `range` present ⇒ the review walk's own counters (P7 W5), not the panel's. */
      params: { repoId: string; range?: CommitRange };
      result: { loaded: number; remaining: number; exhausted: boolean };
    };
    'graph.loadMore': {
      /** `range` present ⇒ pages the review walk instead of the panel's own (P7 W5). Scope and
       *  page size come from the repository's stored `kiraSpace.graph.*` settings. */
      params: { repoId: string; pages?: number; range?: CommitRange };
      result: { started: boolean };
    };
    'graph.refresh': {
      params: { repoId: string };
      result: { restarted: boolean };
    };
    /** Client detected an unrecoverable graph stream (corrupted chunk). Records one Operations-log
     *  entry server-side; the message is composed there. Writes nothing to git. */
    'graph.reportFailure': {
      params: { repoId: string; reason: 'corrupted' };
      result: Record<string, never>;
    };
    /** Called when the review view targets a branch (no `base`) and again with an explicit `base` on
     *  each picker override. Both paths run the `merge-base` and range-count checks. */
    'review.resolveBase': {
      params: {
        repoId: string;
        branch: string;
        base?: string;
      };
      result: BaseResolution;
    };
    /** From the panel webview: reveal the sidebar view on this branch. The host reveals the view and
     *  pushes `review.target`. Returns nothing. */
    'review.open': {
      params: { repoId: string; branch: string };
      result: Record<string, never>;
    };
    /** Reviewed lines that left the current content (file reverted or deleted, lines deleted,
     *  snapshot overwritten by a re-mark), committed and uncommitted. Captures any pending removal
     *  first, then lists every undismissed entry. Text is cut at 64 KiB. */
    'review.removed.list': {
      params: { repoId: string; branch: string; base: string };
      result: { readonly entries: readonly ReviewRemovedEntry[] };
    };
    /** Hides removed entries for good; ids of another branch dismiss nothing. */
    'review.removed.dismiss': {
      params: { repoId: string; branch: string; ids: readonly string[] };
      result: { readonly dismissed: number };
    };
    /** The range's file list: the three-dot (merge-base) diff's file set, each joined to its stored
     *  review record by blob-oid equality so "changed since review" never spawns a diff. */
    'review.files': {
      params: { repoId: string; branch: string; base: string };
      result: {
        readonly branchTip: string;
        readonly mergeBase: string;
        readonly files: readonly ReviewFileEntry[];
      };
    };
    /** One file's delta since last review plus its projected reviewed ranges. Delta selection runs in
     *  both modes (ranges need the projection); `mode` decides only which patch becomes `body`. */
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
    /** Marks or unmarks a file, whole or in part. No `base`: a write concerns `(repo, branch, path)`
     *  only. `ranges` omitted (not merely empty) means the whole file. Returns the resulting status so
     *  the list updates without re-requesting `review.files`. */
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
    /** Marks or unmarks whole files in one call: one branch-tip resolution, one result per distinct
     *  path in first-seen order. Backs a folder checkbox. */
    'review.markMany': {
      params: { repoId: string; branch: string; paths: readonly string[]; reviewed: boolean };
      result: {
        readonly results: readonly { readonly path: string; readonly review: ReviewFileStatus }[];
      };
    };
    /** Stored text of `path` as last reviewed, from review.db's compressed snapshot (no git read, so
     *  it survives a rewritten or unreachable tip). `absent` = no record or snapshot. */
    'review.snapshot': {
      params: { repoId: string; branch: string; path: string };
      result: {
        readonly kind: 'none' | 'text' | 'binary' | 'tooLarge' | 'absent';
        readonly text: string | null;
        readonly reviewedAtSha: string | null;
      };
    };
    /** Anchors a new comment to `at`, the revision the caller was reading. Required, no default: a
     *  "tip" default silently mis-anchors. Returns the whole comment, id included. */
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
    /** Reopens or addresses one comment. `changed` is false when the id matches nothing. */
    'review.comment.setState': {
      params: { repoId: string; branch: string; id: string; state: ReviewCommentState };
      result: { readonly changed: boolean };
    };
    /** Replaces body and kind; keeps range, anchor, state and reply; clears `sentAt` (the edited
     *  text was never sent). `changed` is false when the id matches nothing. */
    'review.comment.edit': {
      params: { repoId: string; branch: string; id: string; body: string; kind: ReviewCommentKind };
      result: { readonly changed: boolean };
    };
    /** `at` defaults to the branch tip when omitted — the resolved value is echoed back
     *  so a caller never has to guess which coordinates it is holding. */
    'review.comment.list': {
      params: { repoId: string; branch: string; at?: string };
      result: { readonly at: string; readonly comments: readonly ReviewComment[] };
    };
    /** Idempotent and scoped: an id from another (repo, branch) session matches nothing, and an
     *  already-deleted row answers `false`, not an error. */
    'review.comment.remove': {
      params: { repoId: string; branch: string; id: string };
      result: { readonly removed: boolean };
    };
    /** Removes every comment for this (repo, branch) session, nothing else (not `review_file`,
     *  `review_range` or the session row). Returns the removed count. */
    'review.comment.clear': {
      params: { repoId: string; branch: string };
      result: { readonly removed: number };
    };
    /** The AI-paste plain text, produced server-side by `gitreview.FormatComments` — `""`
     *  for a session with no comments. `at` defaults to the branch tip, same as list. */
    'review.comment.export': {
      params: { repoId: string; branch: string; at?: string };
      result: { readonly at: string; readonly text: string };
    };
    /** Durable half of "back to branch selection": identifiers only, to re-ask `setTarget`/`setBase`
     *  on the next resume (every resume re-runs `review.resolveBase`). Answered host-side.
     *  `session: null` clears the stored session for `repoId` (sent by `clearTarget()`) so a cold boot
     *  never jumps back into a stale resume point. */
    'review.session.save': {
      params: {
        repoId: string;
        session: ReviewSessionSnapshot | null;
      };
      result: Record<string, never>;
    };
    /** The read half. Its own round trip: a cold reveal's `repoId` is known only after the view's
     *  `repo.list` resolves. A snapshot older than 14 days (`savedAt`, matching the `review.db`
     *  idle-purge) is expired and answers `{session: null}`. */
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
        /** `%b` with the trailer paragraph removed — the trailers travel structured,
         *  below. */
        readonly body: string;
        readonly trailers: readonly CommitTrailer[];
        readonly signature: { readonly status: SignatureStatus; readonly signer: string };
        /** `%D`, already parsed by `parse/log.ts` — "all refs pointing at this commit". */
        readonly decoration: readonly DecorationRef[];
        /** Which parent `files` is diffed against. Always 0 for a non-merge; always
         *  < parents.length. */
        readonly parentIndex: number;
        readonly files: readonly FileChange[];
      };
    };
    /** Status bar's one-line query; never a whole-file blame. Blames the working tree, or the blob at
     *  `rev` when given. `sha` is the all-zero sentinel for a line in no commit yet (unsaved edit);
     *  callers check it before routing `revealCommit`. */
    'blame.line': {
      params: { repoId: string; path: string; line: number; rev?: string };
      result: {
        readonly sha: string;
        readonly author: string;
        readonly authorTimeSeconds: number;
        readonly summary: string;
      };
    };
    /** Uncommitted-changes strip click-through: every staged/unstaged/untracked change against HEAD
     *  (or the empty tree when HEAD is unborn), in the `FileChange` shape `commit.detail` produces. No
     *  `sha`, `parents`, `author` or `subject`: the working tree is not a commit. */
    'working.detail': {
      params: { repoId: string };
      result: { readonly files: readonly FileChange[] };
    };
    /** Opens the working-tree diff for one file. The one path in this contract that sends a live
     *  on-disk path (other `editor.*` documents are immutable history). Answered host-side.
     *  `status === 'deleted'` opens no diff. */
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
        /** From the same `FileChange` — passed so the argv can name both sides (probe P2). */
        originalPath?: string;
        parentIndex?: number;
      };
      result: {
        readonly sha: string;
        readonly parentIndex: number;
        /** The pre-image revision, or null for a root commit (diffed against the empty tree). */
        readonly baseSha: string | null;
        /** Echoed so the view has status, rename arrow and counts without a second lookup. */
        readonly change: FileChange;
        readonly body: FileDiffBody;
      };
    };
    /** "Open in editor": hands the two blobs to the host's native diff. `pinned` is required (a
     *  forgotten one is a type error): `true` opens a permanent tab, `false` a preview. `fallbackSha`
     *  serves the stash tree: its `-u` untracked files live only in the third parent
     *  (`entry.untrackedSha`), so when `path` is not among `sha`'s changed files the handler retries
     *  `commit.detail` against `fallbackSha` instead of throwing. */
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
    /** Review sidebar diff: a two-revision comparison for one path (not one commit's parent-child
     *  pair). Answered host-side. `status` is carried because `review.files` already knows which side
     *  is `{kind: 'empty'}`. Both sides are sha-addressed, never a branch name; `branch` is carried so
     *  the right document is marked as that branch's tip (the fourth virtual-key field), which anchors
     *  comments and hunk marks exactly. Content cached per URI and never invalidated would mis-anchor
     *  against moved content, and a `range` left side of `base` would disagree with the three-dot file
     *  list about what the branch changed. */
    'editor.openRangeDiff': {
      params: {
        repoId: string;
        /** The review session's branch — carried so the right-hand document can be marked as
         *  its tip (G13 D8a), never itself a revision on either side of the diff. */
        branch: string;
        /** The branch tip's own commit sha: the right-hand document's revision. */
        branchTip: string;
        /** Left document's revision: the merge base in `range` mode, the file's `reviewedAtSha` in
         *  `sinceReview` mode when changed. Always a commit sha. */
        leftRev: string;
        /** What to call the left side in the tab title (`main`, `your last review`). Display
         *  only. */
        leftLabel: string;
        path: string;
        originalPath?: string;
        status: 'added' | 'deleted' | 'modified' | 'renamed';
        /** G21 D13 — same meaning and same mapping as `editor.openDiff`'s own `pinned`. */
        pinned?: boolean;
      };
      result: Record<string, never>;
    };
    /** "Open all changes": composes the file list from one `commit.detail` (not N `editor.openDiff`
     *  round trips), reusing `editor.openDiff`'s `DocumentRef` derivation. Opens every file as a
     *  preview tab; a bulk open must not permanently pin the whole strip. */
    'editor.openAllChanges': {
      params: { repoId: string; sha: string; parentIndex?: number };
      result: {
        readonly opened: number;
        readonly failed: number;
        readonly mode: 'multiDiff' | 'tabs';
      };
    };
    /** `line` in is 1-based in `rev`'s version of `path`: the UI maps the cursor row to the historical
     *  revision. `line` out is the line actually revealed; equal on every branch except `liveFile`,
     *  where the handler re-maps across the commit-to-worktree drift so the UI needs no second mapping
     *  or round trip. */
    'editor.goToFile': {
      params: { repoId: string; rev: string; path: string; line: number };
      result: GoToFileOutcome;
    };
    /** `label` is for the host's log line only — never the content, which may be a whole
     *  message. */
    'clipboard.write': {
      params: { text: string; label: string };
      result: Record<string, never>;
    };
    'refs.list': {
      params: { repoId: string };
      /** Two spawns: heads+remotes `--sort=-committerdate`, tags `--sort=-v:refname` (§7.9's
       *  version-aware sort, which git does correctly and JS does not). */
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
    /** The stash's own file list for the detail pane — tracked and, with `-u`, untracked, from
     *  one `stash show --numstat/--name-status -z -u -M -C` pair. */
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
      /** The strategy resolves from this repo's stored `kiraSpace.pull.strategy`. */
      params: { repoId: string; branch: string };
      result: PullPreflight;
    };
    'remote.pushPreflight': {
      params: { repoId: string; branch: string; remote: string };
      result: PushPreflight;
    };
    /** One key for all five `RemoteOpKind`s, never routed through `op.run`: a remote op is
     *  killable/streaming and reuses the write queue's `busy` flag, which local synchronous ops do not need. */
    'remote.run': {
      params: RemoteOpParams;
      result: RemoteOpResult;
    };
    /** No-op if the named op already finished or never ran. A second concurrent op is rejected with
     *  `OperationInProgress`, not queued; this cancels the one in flight. */
    'remote.cancel': {
      params: { repoId: string };
      /** false when there was nothing to cancel (already finished, never running, or the op is
       *  past its killable phase — push/forcePush/deleteRemoteBranch/pull's merge-rebase phase)
       *  — never an error: a cancel racing a just-finished op is an ordinary outcome, not a
       *  fault. */
      result: { readonly cancelled: boolean };
    };
    /** One request, one cancellable read — no cancel key, no second walk session.
     *  Superseded by the caller's own `AbortSignal`, which the bound call already threads to the spawn.
     *  Refs/Both are resolved entirely client-side against `RefsState`;
     *  this request is commits-only. */
    'search.run': {
      params: { repoId: string; query: SearchQueryParams; limit?: number };
      result: SearchRunResult;
    };
    /** The blob at `<rev>:<path>`, for read-only text documents. Text only: a binary
     *  blob is refused rather than encoded. */
    'file.read': {
      params: { repoId: string; rev: string; path: string };
      result:
        | { readonly kind: 'found'; readonly content: string }
        | { readonly kind: 'missing' }
        | { readonly kind: 'binary' }
        | { readonly kind: 'tooLarge'; readonly bytes: number; readonly limitBytes: number };
    };
    /** D14a's decision procedure, minus the part only the editor host can do. The host maps
     *  `line` through `hunks` with `@kira/git-core`'s `mapLineAcrossDiff` and then reveals; it
     *  never asks the filesystem or the object database anything itself. */
    'file.goToTarget': {
      params: { repoId: string; rev: string; path: string };
      result:
        | {
            readonly kind: 'live';
            readonly absPath: string;
            /** `null` ⇒ do not re-map: identical file, a path git cannot see, over the patch
             *  cap, or a spawn that failed. A refinement declining to fire is never an error. */
            readonly hunks: readonly DiffHunk[] | null;
          }
        | { readonly kind: 'historical'; readonly rev: string; readonly path: string }
        | {
            readonly kind: 'unavailable';
            readonly reason: 'notInRevision' | 'binary' | 'tooLarge';
          };
    };
    /** Reads repoId's own stored settings — every leaf is scoped by repoId. */
    'repoSettings.get': {
      params: { repoId: string };
      result: RepoSettingsSnapshot;
    };
    /** Writes only the leaves the caller patched and returns the resulting snapshot —
     *  the same "patch, don't replace" discipline `RepoSettingsPatch` states at its own type.
     *  Also triggers `repoSettings.changed` (below) to every connected client, not only this
     *  one. */
    'repoSettings.set': {
      params: { repoId: string; patch: RepoSettingsPatch };
      result: RepoSettingsSnapshot;
    };
    /** Per-commit PR lookup, driven by the graph indicator and the detail pane's own selection
     *: `ChangeRequestState.select`'s 300ms-debounced, abort-and-recheck request. Answered entirely by
     *  the Go server */
    'commit.resolveChangeRequests': {
      params: { repoId: string; sha: string };
      result: ChangeRequestLookup;
    };
    /** Per-branch PR lookup, upstream's own branch-tip badge plus the reaper's own eager
     *  purge trigger — `state=all` server-side, so this is the one lookup that can report a PR
     *  that has since closed or merged. */
    'branch.resolveChangeRequest': {
      params: { repoId: string; branch: string };
      result: ChangeRequestLookup;
    };
    /** The persisted change request index: every branch's change requests in one read,
     *  from SQLite and so answering before any host call. Same-repo heads only. Go-served. */
    'branch.changeRequestIndex': {
      params: { repoId: string };
      result: ChangeRequestIndex;
    };
    /** Syncs the index now (within the server's min gap and rate limit gates). `focused: false`
     *  only records that the window blurred, slowing the periodic cadence. `wait` blocks until the
     *  run ends. Go-served. */
    'branch.syncChangeRequests': {
      params: { repoId: string; focused?: boolean; wait?: boolean };
      result: Record<string, never>;
    };
    /** Server-composed: the renderer names a PR by number, never a URL (the boundary
     *  `GitHostService.OpenChangeRequestURL`'s own host/path check already defends). `null` when
     *  the host is off or no provider matches the remote — the same "disabled collapses to nothing"
     *  posture `ChangeRequestLookup` already takes. Go-served. */
    'changeRequest.browserUrl': {
      params: { repoId: string; number: number };
      result: { readonly url: string } | { readonly url: null };
    };
    /** Fresh review facts of the branch's change request. Go-served. */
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
    /** Posts a conversation comment on the change request. Go-served. */
    'changeRequest.comment': {
      params: { repoId: string; number: number; body: string };
      result: ChangeRequestPostResult;
    };
    /** Posts a comment on lines of a file at the change request's head (right side). `headSha` is
     *  the commit the line numbers refer to; the server refuses with `headMoved` when the host
     *  head differs. Go-served. */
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
    /** The provider a repository's change-request calls go to under its `kiraSpace.gitHost.provider`
     *  setting; `host: null` when the setting is `off` or no provider matches the origin remote. */
    'gitHost.info': {
      params: { repoId: string };
      result: { readonly host: GitHostInfo | null };
    };
    /** Every registered provider, in registration order — the repository settings choice. */
    'gitHost.providers': {
      params: Record<string, never>;
      result: { readonly providers: readonly GitHostInfo[] };
    };
    /** Host-answered: requests `changeRequest.browserUrl` and hands the URL to the host's browser-open
     *  path; the Go server never answers it. */
    'changeRequest.openExternal': {
      params: { repoId: string; number: number };
      result: Record<string, never>;
    };
    /** Opens a URL `linkify.ts` found in a commit message body in the OS browser. Unlike the PR row it
     *  cannot be server-composed: the URL is the untrusted renderer content. Host-answered; each host
     *  refuses anything that is not a well-formed http(s) URL before its OS-open call. */
    'link.openExternal': {
      params: { url: string };
      result: Record<string, never>;
    };
    /** One spawn (`git worktree list --porcelain -z`), never cached. */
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
    /** Reveal a review commit in the graph, from either host. Replaces the `command:` webview link
     *  (no `command:` handler exists in a Wails WebView). Host-answered: the desktop emits `ui.action`'s
     *  `revealCommit` onto the pinned graph tab. `revealed: false` is a real answer: this window has no
     *  record of the repository or no pinned graph tab open. */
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
    /** Fanned out to every connected client when `repoSettings.set` succeeds anywhere. `repoId` names
     *  the repo; each viewer decides relevance. */
    'repoSettings.changed': { repoId: string; settings: RepoSettingsSnapshot };
    /** Auto-fetch stopped (non-null) or re-armed (`null`) for a held repository. */
    'autoFetch.changed': { repoId: string; autoFetch: AutoFetchStatus | null };
    /** Host -> the review view only: "review this branch instead". */
    'review.target': { repoId: string; branch: string };
    /** Throttled to 100ms — live progress for whichever `remote.run` is in flight. */
    'remote.progress': RemoteProgress;
    /** Host to the webview the action targets: the graph panel for every mutating op, the review
     *  sidebar for 'toggleFileReviewed'. A palette command routed to the affordance the toolbar or
     *  context menu already drives, never a second implementation. */
    'ui.action': {
      readonly action: UiActionKind;
      /** Present only for actions that name a commit ('revealCommit'). Host ->
       *  webview only; the Go server neither emits nor parses ui.action. */
      readonly target?: { readonly repoId: string; readonly sha: string };
    };
  };
  streams: {
    'graph.stream': {
      params: {
        repoId: string;
        /** Honored with `range` present or absent: the server reuses the same walk and row cache across
         *  every `graph.stream` call for one range spec, and `review.ts`'s `loadMore` resumes past what
         *  it applied instead of re-streaming from row 0. */
        resumeThroughRow?: number;
        /** Present ⇒ walk `<base>..<branch>` instead of the repo's `graph.scope` rev set,
         *  against this repo's own separate review walk. Chunk shape is byte-for-byte the same. */
        range?: CommitRange;
      };
      chunk: {
        readonly repoId: string;
        readonly seq: number;
        /** Absolute row indices, not chunk-relative. */
        readonly from: number;
        readonly to: number;
        /** §5.4 made observable; W9 renders it, P4 keeps it. */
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
