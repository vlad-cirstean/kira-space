import { t } from '@theme/i18n';

/**
 * Why a write control is disabled. Read-only explains it only when it is the cause; a non-writing
 * adapter gets the structural reason. `stale` wins.
 */
export function writeDisabledReason(capFlag: boolean | undefined, stale = false): string {
  if (stale) return t('studio.common.connectionLost.tooltip');
  return t(
    capFlag === false
      ? 'studio.common.writeUnsupported.tooltip'
      : 'studio.common.connectionReadOnly.tooltip',
  );
}
