/** One entry of `git stash list`. */
export interface StashEntry {
  /**
   * The N in `stash@{N}` at read time. Positional and unstable, never an identity: every mutating
   * argv using it is guarded by `sha` (git refuses a raw sha for `pop`/`drop`, and `stash branch
   * <name> <sha>` skips the drop), and the caller verifies `rev-parse stash@{N}` still equals `sha`
   * just before writing.
   */
  readonly index: number;
  /** The stash commit's own sha. */
  readonly sha: string;
  /**
   * Parent 1, the base commit and the merge base every pop prediction must pass (P9 probe 2:
   * omitting `--merge-base=<stash^>` makes a conflicting pop report clean).
   */
  readonly baseSha: string;
  /**
   * `baseSha`'s commit subject. `git stash list` cannot format a parent's subject, so
   * `queries.ts`'s `stashList` fetches it with one batch `log --no-walk` spawn over every distinct
   * `baseSha`. Empty if a batch omitted a sha, which must never fail the list.
   */
  readonly baseSubject: string;
  /** Parent 2 — the index tree commit. Held so the graph's helper-commit filter (P9 probe 7)
   *  can drop it by sha; not otherwise consumed. */
  readonly indexSha: string;
  /**
   * Parent 3, present iff `-u` was passed to `stash push`. Does not imply untracked content exists
   * (P9 probe 1: `-u` with nothing untracked still mints an empty third parent); the file list
   * comes from `ls-tree -r --name-only <untrackedSha>`.
   */
  readonly untrackedSha: string | undefined;
  /**
   * `%gs`, the reflog subject: what `git stash list` shows and what survives `stash store -m`. Not
   * `%s`, the commit subject from push time, which diverges once a `store` runs.
   */
  readonly message: string;
  /** Parsed out of `message`'s `WIP on <b>:` / `On <b>:` prefix; `null` on a detached-HEAD
   *  stash (`On (no branch): …`). */
  readonly branch: string | null;
  readonly timestamp: number; // unix seconds
  /**
   * Tracked files the stash changes, from the one `stash list --numstat` spawn. Untracked files are
   * never counted: `-u` means `--patch` there, so seeing them costs a spawn per entry.
   * `includedUntracked` flags their possible presence; `stash.show` gives the list.
   */
  readonly fileCount: number;
  /** `untrackedSha !== undefined` — see that field's own doc comment on why this, not
   *  `hasUntracked`, is the honest name. */
  readonly includedUntracked: boolean;
}
