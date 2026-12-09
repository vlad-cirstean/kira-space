import { t } from '@theme/i18n';
import { useConfirmDialogStore } from '@workbench/state/confirmDialog';
import { defineStore } from 'pinia';
import { ref } from 'vue';

export type ReposTab = 'repos' | 'folders' | 'files';

export const useAdeReposUiStore = defineStore('adeReposUi', () => {
  const tab = ref<ReposTab>('repos');
  const selectedRepoId = ref<string | null>(null);
  const dirty = ref(false);

  /** Resolves true when the caller may leave: nothing unsaved, or the user discards it. */
  async function leave(): Promise<boolean> {
    if (!dirty.value) return true;
    const discard = await useConfirmDialogStore().confirm({
      title: t('space.ade.workflowDiscardConfirm.title'),
      message: t('space.ade.repos.discardConfirm.body'),
      confirmLabel: t('common.action.discard.label'),
      tone: 'danger',
    });
    if (discard) dirty.value = false;
    return discard;
  }

  async function setTab(next: ReposTab): Promise<void> {
    if (next === tab.value) return;
    if (!(await leave())) return;
    tab.value = next;
  }

  async function pickRepo(id: string): Promise<void> {
    if (id === selectedRepoId.value && tab.value === 'repos') return;
    if (!(await leave())) return;
    selectedRepoId.value = id;
    tab.value = 'repos';
  }

  return { tab, selectedRepoId, dirty, leave, setTab, pickRepo };
});
