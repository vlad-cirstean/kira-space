/**
 * One `for-each-ref` row. Heads, remote-tracking branches and tags are one record type
 * discriminated on the refname prefix, as `for-each-ref` returns them; three types would need three
 * near-identical parsers.
 */
export type RefKind = 'branch' | 'remoteBranch' | 'tag';

export interface RefTrack {
  readonly ahead: number;
  readonly behind: number;
}

/**
 * Tagger identity and subject of an annotated tag, `undefined` for a lightweight one. Read from
 * `%(contents:subject)` only when `objecttype === "tag"` (`parse/refs.ts`): on a lightweight tag
 * that placeholder returns the pointed-at commit's subject, which would read as an annotation.
 */
export interface TagAnnotation {
  readonly tagger: string;
  readonly date: number; // unix seconds
  readonly subject: string;
  /**
   * The tag message body after the subject line, from `%(contents:body)`. Only the tags-only
   * spawn's NUL framing supplies it (`parse/refs.ts`): a raw LF in a body cannot survive the
   * LF-framed spawns.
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
   * Absolute path of the worktree that has this ref checked out, when it is not this session's own;
   * `undefined` otherwise. `%(worktreepath)` is set for both, so the service subtracts its own
   * toplevel (`git/src/repoService.ts`'s `refs()`).
   */
  readonly checkedOutIn: string | undefined;
  /** Present iff this is an annotated tag (`objectType === "tag"`). `undefined` for a
   *  lightweight tag or for a branch/remote-branch ref. */
  readonly annotation: TagAnnotation | undefined;
}
