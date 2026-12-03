/**
 * One `for-each-ref` row. Heads, remote-tracking branches and tags are one record type
 * discriminated on the refname prefix; three types would need three near-identical parsers.
 */
export type RefKind = 'branch' | 'remoteBranch' | 'tag';

export interface RefTrack {
  readonly ahead: number;
  readonly behind: number;
}

/**
 * Annotated tag's tagger and subject, `undefined` when lightweight: read only for `objecttype ===
 * "tag"`, as a lightweight tag's `%(contents:subject)` is the commit's.
 */
export interface TagAnnotation {
  readonly tagger: string;
  readonly date: number; // unix seconds
  readonly subject: string;
  /**
   * Tag message body from `%(contents:body)`, supplied only by the tags-only spawn's NUL framing; a
   * raw LF cannot survive LF framing.
   */
  readonly body: string;
}

export interface RefRecord {
  /** Full refname, e.g. `refs/heads/main`. */
  readonly refname: string;
  readonly kind: RefKind;
  /** `refname` with its `refs/heads|remotes|tags/` prefix stripped, e.g. `origin/main`. */
  readonly shortName: string;
  /** `%(objectname)` verbatim. For an annotated tag this is the TAG OBJECT's sha, not the
   *  commit's; this field must never be silently peeled here. */
  readonly objectId: string;
  readonly objectType: 'commit' | 'tag' | 'tree' | 'blob';
  /** For an annotated tag: the commit it points at. Undefined for anything else. */
  readonly peeledObjectId: string | undefined;
  /** Full refname of the upstream, if this is a branch with one configured. */
  readonly upstream: string | undefined;
  readonly track: RefTrack | 'gone' | undefined;
  readonly committerDate: number; // unix seconds
  readonly isHead: boolean;
  /**
   * Worktree path with this ref checked out, `undefined` for this session's own: `%(worktreepath)`
   * covers both, so the service subtracts its toplevel.
   */
  readonly checkedOutIn: string | undefined;
  /** Present iff this is an annotated tag (`objectType === "tag"`). `undefined` for a
   *  lightweight tag or for a branch/remote-branch ref. */
  readonly annotation: TagAnnotation | undefined;
}
