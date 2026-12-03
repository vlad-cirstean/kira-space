/**
 * The remote-op vocabulary: structural copies of `@kira/git-ipc`'s types (`core` and `ipc` depend
 * on nothing). No `wireConformance.spec.ts` exists here, so they are kept honest by hand, like
 * `HeadState` and `DecorationRef`.
 */
import type { InProgressOperation, OpErrorKind } from './operation.ts';
import type { HeadState } from './repo.ts';

export type PullStrategy = 'ff-only' | 'merge' | 'rebase';

/** Where a resolved pull strategy came from, so the UI can say so before running. */
export type PullStrategySource =
  | 'explicit' // the user picked it for this invocation
  | 'setting' // kiraSpace.pull.strategy
  | 'branchConfig' // branch.<name>.rebase
  | 'pullConfig' // pull.rebase / pull.ff
  | 'default'; // kira-space's own ff-only fallback

/**
 * Which remote operation `remote.run` performs: one key, five kinds, not a fifth arm of `op.run`.
 */
export type RemoteOpKind = 'fetch' | 'push' | 'pull' | 'forcePush' | 'deleteRemoteBranch';

/** One ref an operation moved, for the UI's "what happened" summary. */
export interface RefUpdate {
  readonly ref: string;
  readonly from: string | null; // null = created
  readonly to: string | null; // null = deleted
  readonly forced: boolean;
}

/** `RepoService.runRemoteOp`'s request; the wire adds `repoId`, as with `OpRequest`. */
export interface RemoteOpRequest {
  readonly kind: RemoteOpKind;
  readonly remote: string;
  /** Required for every kind except plain `fetch` (which can target `"--all"`). */
  readonly branch: string | undefined;
  /**
   * `push` only: create the upstream tracking relationship if none exists
   * (`PushPreflight.wouldSetUpstream`).
   */
  readonly setUpstream: boolean;
  /** `fetch`/`pull`'s fetch phase only. */
  readonly prune: boolean;
  /** `fetch` and `pull`'s fetch phase only; off by default even when `prune` is on. */
  readonly pruneTags: boolean;
  /** `pull` only: the preflight-resolved strategy or the user's explicit pick. */
  readonly strategy: PullStrategy | undefined;
  /**
   * `pull` with `strategy: "rebase"` only: `true` runs `git rebase --rebase-merges`, else a plain
   * linearizing rebase.
   */
  readonly rebaseMerges: boolean | undefined;
  /**
   * `forcePush` only: the `PushPreflight.remoteTip` the dialog showed, `null` for nothing to
   * overwrite. `runRemoteOp` re-reads the ref before spawning; a mismatch fails with
   * `LeaseViolation` even where git's lease would not object (a background auto-fetch can satisfy
   * it).
   */
  readonly expectedRemoteTip: string | null | undefined;
  /**
   * `forcePush` only: `true` selects plain `--force`, else `--force-with-lease
   * --force-if-includes`. Plain force sits behind a harder client confirmation with no typed value
   * to re-check, so the server verifies only which argv it builds.
   */
  readonly plainForce: boolean | undefined;
  /**
   * `forcePush` or `deleteRemoteBranch` on a protected branch only: the typed name, checked
   * server-side against `protectedBranches`, never trusted from the UI alone.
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
         * `HookRejected` only: the hook's `remote: ` output with the prefix stripped
         * (`GitError.remoteMessage`), the actionable part of git's output.
         */
        readonly remoteMessage: string | undefined;
      }
    | undefined;
  readonly updates: readonly RefUpdate[];
  readonly head: HeadState;
  readonly inProgress: InProgressOperation | null;
}
