import type { ReviewComment } from '@kira/git-ipc';

export type ReviewThreadState = 'open' | 'sent' | 'answered' | 'resolved';

/** The word a thread reads as; the desktop derives the same one. */
export function reviewThreadState(comment: ReviewComment): ReviewThreadState {
  if (comment.state === 'addressed') return 'resolved';
  if (comment.sentAt === null) return 'open';
  const last = comment.replies.at(-1);
  // A reply older than the send answered an earlier one.
  return last?.author === 'agent' && last.at >= comment.sentAt ? 'answered' : 'sent';
}
