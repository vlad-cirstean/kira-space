import { defineStore } from 'pinia';
import { ref } from 'vue';
import { prefetchCandidates } from '../queries';

export const useAdeAddUiStore = defineStore('adeAddUi', () => {
  const addOpen = ref(false);
  const attachTo = ref<{ taskId: string; title: string } | null>(null);

  function openAttach(taskId: string, title: string): void {
    attachTo.value = { taskId, title };
    addOpen.value = true;
    void prefetchCandidates();
  }

  return { addOpen, attachTo, openAttach };
});
