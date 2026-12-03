import { defineStore } from 'pinia';
import { ref } from 'vue';
import type { VariablesSection } from '../variablesForm';

// Collection or environment file the variables dialog edits; null when closed.
export const useApiVariablesDialogStore = defineStore('apiVariablesDialog', () => {
  const file = ref<string | null>(null);
  /** The tab the dialog opens on. */
  const tab = ref<VariablesSection>('yaml');

  function open(name: string, on: VariablesSection): void {
    file.value = name;
    tab.value = on;
  }

  function close(): void {
    file.value = null;
  }

  return { file, tab, open, close };
});
