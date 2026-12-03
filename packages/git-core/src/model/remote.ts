/**
 * The remote-op vocabulary: `PullStrategy`, `PullStrategySource`, `RemoteOpKind`, `RefUpdate`,
 * `RemoteOpRequest` and `RemoteOpResult` are structural copies of `@kira/git-ipc`'s (`core` and
 * `ipc` depend on nothing, so neither imports the other). No `wireConformance.spec.ts` exists here
 * (see `@kira/git-ipc`'s `contract.ts`), so they are kept honest by hand, like `HeadState` and
 * `DecorationRef`.
 */
import type { InProgressOperation, OpErrorKind } from './operation.ts';
import type { HeadState } from './repo.ts';

export type PullStrategy = 'ff-only' | 'merge' | 'rebase';

/** Where a resolved pull strategy came from, so the UI can say so before running it. */
export type PullStrategySource =
  | 'explicit' // the user picked it for this invocation
  | 'setting' // kiraSpace.pull.strategy
  | 'branchConfig' // branch.<name>.rebase
  | 'pullConfig' // pull.rebase / pull.ff
  | 'default'; // kira-space's own ff-only fallback

/** Which remote operation `remote.run` is being asked to perform. One key, five kinds — not a fifth
 *  arm of `op.run`'s union. */
export type RemoteOpKind = 'fetch' | 'push' | 'pull' | 'forcePush' | 'deleteRemoteBranch';

/** One ref an operation moved, for the UI's "what happened" summary. */
export interface RefUpdate {
  readonly ref: string;
  readonly from: string | null; // null = created
  readonly to: string | null; // null = deleted
  readonly forced: boolean;
}

/**
 * `RepoService.runRemoteOp`'s request: no `repoId` in it, the wire adds it alongside, as with
 * `OpRequest`.
 */
export interface RemoteOpRequest {
  readonly kind: RemoteOpKind;
  readonly remote: string;
  /** Required for every kind except plain `fetch` (which can target `"--all"` with no single
   *  branch in play). */
  readonly branch: string | undefined;
  /** `push` only: create the upstream tracking relationship if the branch has none yet
   *  (`PushPreflight.wouldSetUpstream`). */
  readonly setUpstream: boolean;
  /** `fetch`/`pull`'s fetch phase only. */
  readonly prune: boolean;
  /** `fetch`/`pull`'s fetch phase only — off by default even when `prune` is on. */
  readonly pruneTags: boolean;
  /** `pull` only: the strategy to run — the preflight-resolved one, or the user's explicit
   *  pick. */
  readonly strategy: PullStrategy | undefined;
  /** `pull` + `strategy: "rebase"` only. `true` runs `git rebase --rebase-merges`; `false`/
   *  `undefined` runs a plain, linearizing `git rebase`. `undefined` for every other kind. */
  readonly rebaseMerges: boolean | undefined;
  /**
   * `forcePush` only: the `PushPreflight.remoteTip` the confirmation dialog showed, `null` for
   * "nothing to overwrite". `RepoService.runRemoteOp` re-reads the remote-tracking ref just before
   * spawning and compares: a mismatch fails with `LeaseViolation` before any push, even when git's
   * bare `--force-with-lease --force-if-includes` would not object (a background auto-fetch can
   * satisfy git's lease by moving the ref to the value that collided while the user still sees a
   * stale `remoteTip`). `undefined` for every other kind.
   */
  readonly expectedRemoteTip: string | null | undefined;
  /**
   * `forcePush` only: `true` selects plain `--force`, `false` or `undefined` the default
   * lease-based `--force-with-lease --force-if-includes`. Plain `--force` sits behind a second,
   * harder-worded client confirmation with no typed value a server could re-check, so the server
   * only verifies which argv it builds. `undefined` for every other kind.
   */
  readonly plainForce: boolean | undefined;
  /**
   * `forcePush` or `deleteRemoteBranch` against a protected branch only: the typed branch name,
   * checked server-side against the server-owned `protectedBranches` setting, never trusted from
   * the UI alone. `undefined` otherwise.
   */
  readonly confirmToken: string | undefined;
}

export interface RemoteOpResult {
  readonly ok: boolean;
  readonly error:
    | {
        readonly kind: OpErrorKind;
        readonly message: string;
        /**
         * `HookRejected` only: the hook's `remote: `-prefixed output with the prefix stripped
         * (`GitError.remoteMessage`), the only actionable part of a wall of git output. `undefined`
         * for every other kind, or a `HookRejected` with no `remote: ` lines.
         */
        readonly remoteMessage: string | undefined;
      }
    | undefined;
  readonly updates: readonly RefUpdate[];
  readonly head: HeadState;
  readonly inProgress: InProgressOperation | null;
}
