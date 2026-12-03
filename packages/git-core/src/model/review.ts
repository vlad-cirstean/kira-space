/**
 * 1-based, inclusive, new-side (branch-tip) line numbers on the wire. Copies `@kira/git-ipc`'s
 * `LineRange` so `reviewRanges.ts` needs no wire dependency. Base resolution runs server-side.
 */
export interface LineRange {
  readonly start: number;
  readonly end: number;
}
