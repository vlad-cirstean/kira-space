import type { ReviewComment } from '@kira/git-ipc';

export type ReviewThreadState = 'open' | 'sent' | 'answered' | 'resolved';

/** The word a thread reads as; the desktop derives the same one. */
export function reviewThreadState(comment: ReviewComment): ReviewThreadState {
  if (comment.state === 'addressed') return 'resolved';
  if (comment.sentAt === null) return 'open';
  return comment.replies.at(-1)?.author === 'agent' ? 'answered' : 'sent';
}
