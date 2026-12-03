import type { RevealResult } from '@shared/domain/variables';
import { t } from '@theme/i18n';
import { useConfirmDialogStore } from '@workbench/state/confirmDialog';

// The one reveal loop shared by revealVariable and revealHistoryEntry (state/variables.ts) and the Copy as curl loop (state/curl.ts, which calls revealVariable). The four-outcome switch and recurse-once-on-confirmation shape were identical in all three; project/state/connectionReveal.ts keeps its own copy on purpose, since sharing needs a home both project/** and http/** may import, the Studio/Api coupling this boundary prevents.
// Returns this call's own outcome (the revealed plaintext, else `undefined` for cancelled, still-unavailable or errored), not `void`: a caller re-reading a shared reveal map after the await cannot tell a fresh cancellation from a stale success of an earlier reveal of the same id.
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
          title: t('studio.api.reveal.revealConfirm.title'),
          message: prompt,
          confirmLabel: t('common.action.show.label'),
          tone: 'primary',
        });
        return ok ? await handle(await call(true)) : undefined;
      }
      default:
        onError(result.error ?? t('studio.api.reveal.failed.error'));
        return undefined;
    }
  };
  return await handle(await call(false));
}
