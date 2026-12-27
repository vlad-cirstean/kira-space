import { GIT } from '../../ui/support/reviewHunkDiff';

/** The git answers of a review of `count` files, every file `lines` long. */
export function bigReviewStream(count: number, lines: number) {
  const files = Array.from({ length: count }, (_, i) => ({
    change: {
      kind: 'modified',
      path: `pkg${String(i % 40).padStart(2, '0')}/sub${i % 7}/file${String(i).padStart(4, '0')}.ts`,
      similarity: 0,
    },
    review: { kind: i % 2 ? 'full' : 'none', changedSinceReview: i % 10 === 0 },
  }));
  const text = Array.from({ length: lines }, (_, i) => `export const v${i} = ${i};\n`).join('');
  return {
    ...GIT,
    extraResults: {
      ...GIT.extraResults,
      'review.files': { ...GIT.extraResults['review.files'], files },
      'file.read': { kind: 'found', content: text },
      'review.snapshot': { kind: 'none', text: null, reviewedAtSha: null },
      'review.fileDiff': {
        path: 'x',
        deltaSource: 'noSnapshot',
        body: { kind: 'text', hunks: [] },
        reviewedRanges: [],
        lineCount: lines,
        reviewedAtSha: null,
      },
      'review.mark': { review: { kind: 'full', changedSinceReview: false } },
      'review.markMany': { results: [] },
    },
  };
}
