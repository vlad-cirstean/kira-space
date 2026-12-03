import type { CommitTrailer } from './diff.ts';

export interface CommitIdentity {
  readonly name: string;
  readonly email: string;
  readonly timestamp: number; // unix seconds
}

export type DecorationRef =
  | { readonly kind: 'branch'; readonly name: string; readonly isHead: boolean }
  | { readonly kind: 'remoteBranch'; readonly name: string }
  | { readonly kind: 'tag'; readonly name: string }
  /** Detached HEAD pointing directly at this commit, with no branch in the decoration list. */
  | { readonly kind: 'head' }
  /**
   * A stash entry, recognized only by `parseDecorationToken`; `index` (`stash@{N}`) is synthesised
   * from the stash list, as `--decorate` names only `refs/stash`'s tip.
   */
  | { readonly kind: 'stash'; readonly index: number };

export interface CommitRecord {
  readonly sha: string;
  /** Empty for a root commit; 3+ entries for an octopus merge. */
  readonly parents: readonly string[];
  readonly author: CommitIdentity;
  readonly committer: CommitIdentity;
  readonly subject: string;
  readonly decoration: readonly DecorationRef[];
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
  /** Set for `renamed`/`copied` only. */
  readonly originalPath: string | undefined;
  /** Set for `renamed`/`copied` only — the `-M`/`-C` similarity score, 0-100. */
  readonly similarity: number | undefined;
}

/** `%G?`'s raw signature-verification code: good, bad, unknown key, expired, etc. */
export type SignatureStatus = 'G' | 'B' | 'U' | 'X' | 'Y' | 'R' | 'E' | 'N';

export interface CommitSignature {
  readonly status: SignatureStatus;
  /** `%GS` — empty when `status` is `"N"` (no signature to name a signer for). */
  readonly signer: string;
}

export interface CommitDetail extends CommitRecord {
  /** The message body, trailer paragraph already removed — everything
   *  else after the subject line, per git's own %b convention. */
  readonly body: string;
  /** Git's own `%(trailers:only=true,unfold=true)` parse — folded onto one line each. */
  readonly trailers: readonly CommitTrailer[];
  readonly signature: CommitSignature;
  /** Which parent `files` (and any requested `FileDiff`) is diffed against — 0 for a non-merge. */
  readonly parentIndex: number;
  /**
   * Diffed against one selected parent (default: first); an empty array for a root commit is a real
   * diff against the empty tree.
   */
  readonly files: readonly FileChange[];
}
