import { t } from '@theme/i18n';
import { useConfirmDialogStore } from '@workbench/state/confirmDialog';
import { defineStore } from 'pinia';
import { ref } from 'vue';

export type AgentsTab = 'context' | 'settings';

export const useAdeAgentsUiStore = defineStore('adeAgentsUi', () => {
  const tab = ref<AgentsTab>('context');
  const dirty = ref(false);

  /** Resolves true when the caller may leave: nothing unsaved, or the user discards it. */
  async function leave(): Promise<boolean> {
    if (!dirty.value) return true;
    const discard = await useConfirmDialogStore().confirm({
      title: t('space.ade.workflowDiscardConfirm.title'),
      message:
        tab.value === 'context'
          ? t('space.ade.context.discardConfirm.body')
          : t('space.ade.settings.discardConfirm.body'),
      confirmLabel: t('common.action.discard.label'),
      tone: 'danger',
    });
    if (discard) dirty.value = false;
    return discard;
  }

  async function openTab(next: AgentsTab): Promise<void> {
    if (next === tab.value) return;
    if (!(await leave())) return;
    tab.value = next;
  }

  return { tab, dirty, leave, openTab };
});
