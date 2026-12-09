import type { RevealResult } from '@shared/domain/variables';
import { t } from '@theme/i18n';
import { useConfirmDialogStore } from '../state/confirmDialog';

// The one reveal loop for revealVariable, revealHistoryEntry and Copy as curl. Returns this call's
// own outcome, so a stale success cannot pass for it.
export async function runReveal(
  call: (confirmed: boolean) => Promise<RevealResult>,
  onRevealed: (value: string) => void,
  onError: (message: string) => void,
  prompt: string,
): Promise<string | undefined> {
  const handle = async (result: RevealResult): Promise<string | undefined> => {
    switch (result.outcome) {
      case 'revealed':
        if (result.value === null) return undefined;
        onRevealed(result.value);
        return result.value;
      case 'cancelled':
        return undefined;
      case 'confirmation-required': {
        const ok = await useConfirmDialogStore().confirm({
          title: t('workbench.environments.reveal.revealConfirm.title'),
          message: prompt,
          confirmLabel: t('common.action.show.label'),
          tone: 'primary',
        });
        return ok ? await handle(await call(true)) : undefined;
      }
      default:
        onError(result.error ?? t('workbench.environments.reveal.failed.error'));
        return undefined;
    }
  };
  return await handle(await call(false));
}
