/**
 * The server-side union/subtract computes the stored state; the client never predicts it or writes
 * `reviewedRanges` from this module's output.
 */
import type { DiffHunk } from './diff.ts';
import type { LineRange } from './review.ts';

/** A plain `{start,end}×{line,character}` shape — an editor selection narrowed to what
 *  `selectionToRange` needs, so this module needs no editor import. */
export interface SelectionShape {
  readonly start: { readonly line: number; readonly character: number };
  readonly end: { readonly line: number; readonly character: number };
}

/** Drops invalid ranges (non-integer, `start < 1`, `end < start`), sorts by `start`, and merges
 *  overlapping AND adjacent ranges (`end + 1 === next.start`) into one. */
export function normalizeRanges(ranges: readonly LineRange[]): readonly LineRange[] {
  const valid = ranges.filter(
    (r) => Number.isInteger(r.start) && Number.isInteger(r.end) && r.start >= 1 && r.end >= r.start,
  );
  if (valid.length === 0) return [];
  const sorted = [...valid].sort((a, b) => a.start - b.start || a.end - b.end);
  const merged: LineRange[] = [];
  for (const r of sorted) {
    const last = merged[merged.length - 1];
    if (last && r.start <= last.end + 1) {
      if (r.end > last.end) merged[merged.length - 1] = { start: last.start, end: r.end };
    } else {
      merged.push({ start: r.start, end: r.end });
    }
  }
  return merged;
}

/**
 * Clamps every range into `1..lineCount`, dropping any wholly outside: a selection past an
 * editor-padded last line is not a range the server should store.
 */
export function clampRanges(ranges: readonly LineRange[], lineCount: number): readonly LineRange[] {
  const clamped: LineRange[] = [];
  for (const r of normalizeRanges(ranges)) {
    const start = Math.max(r.start, 1);
    const end = Math.min(r.end, lineCount);
    if (start <= end) clamped.push({ start, end });
  }
  return clamped;
}

/**
 * How much of `target` the `ranges` cover: presentation only, summing overlap length. `ranges` must
 * already be normalized (`normalizeRanges`). Not normalized per call: the one real caller passes
 * `state.reviewedRanges`, which every server-side origin already normalizes, and
 * `updateContextKeys` calls this on every selection change with no debounce.
 */
export function coverage(
  target: LineRange,
  ranges: readonly LineRange[],
): 'none' | 'partial' | 'full' {
  if (target.end < target.start) return 'none';
  const targetLength = target.end - target.start + 1;
  let covered = 0;
  for (const r of ranges) {
    const start = Math.max(r.start, target.start);
    const end = Math.min(r.end, target.end);
    if (start <= end) covered += end - start + 1;
  }
  if (covered <= 0) return 'none';
  return covered >= targetLength ? 'full' : 'partial';
}

/**
 * The modified pane's own line numbers map straight to a `LineRange`: the document is
 * `<branchTip>:<path>`, so no projection is needed.
 */
export function selectionToRange(sel: SelectionShape): LineRange {
  const startLine0 = sel.start.line;
  // A downward drag that lands at column 0 of the next line does not include that line — the usual
  // convention for a full-line selection. A single-line selection is never collapsed away by this
  // rule.
  const endLine0 =
    sel.end.character === 0 && sel.end.line > sel.start.line ? sel.end.line - 1 : sel.end.line;
  return { start: startLine0 + 1, end: Math.max(endLine0, startLine0) + 1 };
}

/**
 * The changed-line span of a hunk, not its context: first to last line that changed and has a
 * new-side image. A pure-deletion hunk yields `undefined` (a `del` line's `newLine` is `undefined`,
 * `contract.ts:110-118`): no branch-tip line is left to carry review state.
 */
export function hunkChangeBlock(hunk: DiffHunk): LineRange | undefined {
  let start: number | undefined;
  let end: number | undefined;
  for (const line of hunk.lines) {
    if (line.kind === 'context') continue;
    if (line.newLine === undefined) continue;
    if (start === undefined) start = line.newLine;
    end = line.newLine;
  }
  return start === undefined || end === undefined ? undefined : { start, end };
}
