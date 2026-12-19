import { t } from '@theme/i18n';
import type { Branch } from '../wire';

/** Where a branch stands against its remote ref: `none` no remote tip, `pushed` the tip is there,
 * `ahead` the remote lags the local tip. One rule for the board, the panel and the phone. */
export function pushState(b: Pick<Branch, 'remoteTip' | 'tip'>): 'none' | 'pushed' | 'ahead' {
  if (!b.remoteTip) return 'none';
  return b.remoteTip === b.tip ? 'pushed' : 'ahead';
}

/** The tracked remote branch as `origin/feat-x`; the inventory reports it as a full ref. */
export const upstreamName = (b: Pick<Branch, 'upstream'>): string =>
  b.upstream.replace(/^refs\/remotes\//, '');

/** `2 new commits on origin/feat-x`: commits on the remote branch this one lacks; `''` at none. */
export function remoteAheadText(b: Pick<Branch, 'upstream' | 'upstreamBehind'>): string {
  return b.upstreamBehind > 0
    ? t('space.ade.branch.remoteAhead.label', {
        count: b.upstreamBehind,
        upstream: upstreamName(b),
      })
    : '';
}

/** `2 files, +3 −1` for a branch's committed change; `''` when absent or empty. */
export function changeSizeText(s: Branch['diffStat']): string {
  if (!s || s.files === 0) return '';
  return t('space.ade.branch.changes.label', {
    count: s.files,
    added: s.added,
    deleted: s.deleted,
  });
}
