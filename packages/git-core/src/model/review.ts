/**
 * 1-based, inclusive, both ends; always new-side (branch-tip) line numbers on the wire. A
 * structural copy of `@kira/git-ipc`'s `LineRange` so `reviewRanges.ts` needs no wire dependency.
 * Base resolution runs server-side (`apps/kira-space/internal/gitreview/resolve.go`).
 */
export interface LineRange {
  readonly start: number;
  readonly end: number;
}
