/** One entry of `git stash list`. */
export interface StashEntry {
  /**
   * The N in `stash@{N}` at read time: positional, unstable, never an identity; callers verify
   * `rev-parse stash@{N}` equals `sha` before writing.
   */
  readonly index: number;
  /** The stash commit's own sha. */
  readonly sha: string;
  /**
   * Parent 1, the base commit every pop prediction must pass as `--merge-base=<stash^>`; omitting
   * it makes a conflicting pop report clean.
   */
  readonly baseSha: string;
  /**
   * `baseSha`'s subject, from one batch `log --no-walk` since `stash list` cannot format a parent
   * subject; empty when omitted, never failing the list.
   */
  readonly baseSubject: string;
  /**
   * Parent 2, the index tree commit, held so the graph's helper-commit filter can drop it by sha.
   */
  readonly indexSha: string;
  /**
   * Parent 3, present iff `-u` was passed, even with nothing untracked; files come from `ls-tree -r
   * --name-only <untrackedSha>`.
   */
  readonly untrackedSha: string | undefined;
  /**
   * `%gs`, the reflog subject `stash list` shows and `stash store -m` keeps; not `%s`, which
   * diverges once a `store` runs.
   */
  readonly message: string;
  /** Parsed from the `WIP on <b>:` or `On <b>:` prefix; `null` for a detached-HEAD stash. */
  readonly branch: string | null;
  readonly timestamp: number; // unix seconds
  /**
   * Tracked files the stash changes, from one `stash list --numstat`; untracked ones cost a spawn
   * per entry, so `includedUntracked` only flags them.
   */
  readonly fileCount: number;
  /** `untrackedSha !== undefined`; see that field for why this, not `hasUntracked`, is honest. */
  readonly includedUntracked: boolean;
}
