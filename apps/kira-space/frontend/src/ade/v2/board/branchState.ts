import { t } from '@theme/i18n';
import type { Branch } from '../wire';

/** Where a branch stands against its remote ref: `none` no remote tip, `pushed` the tip is there,
 * `ahead` the remote lags the local tip. One rule for the board, the panel and the phone. */
export function pushState(b: Pick<Branch, 'remoteTip' | 'tip'>): 'none' | 'pushed' | 'ahead' {
  if (!b.remoteTip) return 'none';
  return b.remoteTip === b.tip ? 'pushed' : 'ahead';
}

/** `2 files, +3 −1` for a branch's committed change; `''` when absent or empty. */
export function changeSizeText(s: Branch['diffStat']): string {
  if (!s || s.files === 0) return '';
  return t('space.ade.branchPanel.changes.label', {
    count: s.files,
    added: s.added,
    deleted: s.deleted,
  });
}
