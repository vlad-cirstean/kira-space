import { t } from '@theme/i18n';

/** Why a write control is disabled. The read-only toggle explains it only when it is the cause; an adapter that
 *  cannot write gets the structural reason. `stale` (data outlived its connection) wins over both. */
export function writeDisabledReason(capFlag: boolean | undefined, stale = false): string {
  if (stale) return t('studio.common.connectionLost.tooltip');
  return t(
    capFlag === false
      ? 'studio.common.writeUnsupported.tooltip'
      : 'studio.common.connectionReadOnly.tooltip',
  );
}
