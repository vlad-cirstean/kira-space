import { defineStore } from 'pinia';
import { ref } from 'vue';

// Per-task note composer state (revealed, text), in memory only: reset on app start, kept across
// switches, pruned when a task leaves the board.
export const useAdeNoteComposerStore = defineStore('adeNoteComposer', () => {
  const opened = ref<Record<string, boolean>>({});
  const drafts = ref<Record<string, string>>({});

  const isOpen = (taskId: string): boolean => opened.value[taskId] ?? false;
  const draftOf = (taskId: string): string => drafts.value[taskId] ?? '';

  function show(taskId: string): void {
    opened.value[taskId] = true;
  }
  function setDraft(taskId: string, text: string): void {
    drafts.value[taskId] = text;
  }
  function clear(taskId: string): void {
    delete opened.value[taskId];
    delete drafts.value[taskId];
  }
  function prune(taskIds: ReadonlySet<string>): void {
    for (const rec of [opened.value, drafts.value]) {
      for (const k of Object.keys(rec)) if (!taskIds.has(k)) delete rec[k];
    }
  }

  return { isOpen, draftOf, show, setDraft, clear, prune };
});
