import { hostWords, t } from '@theme/i18n';
import type { ReviewWindowTarget } from '../wire';
import { reviewGate, useChangeRequestReview } from './useChangeRequestReview';

export interface HostCommentTarget {
  number: number;
  /** The host's short change request word, e.g. "PR". */
  short: string;
  /** Why a post is refused right now; '' when it can go. */
  blocked: string;
}

/** Change request a committed-tab line comment posts to; shares the header's
 * `changeRequest.reviewState` query. `null` when unreadable. */
export function useHostLineComment(
  target: () => ReviewWindowTarget,
  branchTip: string,
): () => HostCommentTarget | null {
  const { state } = useChangeRequestReview(target);
  return () => {
    const s = state.data.value;
    if (s?.kind !== 'ok') return null;
    const short = hostWords(s.host).changeRequestShort;
    const gate = reviewGate(s, 'comment');
    let blocked = gate.reason;
    if (blocked === '' && s.headSha !== branchTip) {
      blocked = t('git.review.comments.host.headMoved.error', { short });
    }
    return { number: s.number, short, blocked };
  };
}
