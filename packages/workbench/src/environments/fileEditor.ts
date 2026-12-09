import { defineStore } from 'pinia';
import { ref } from 'vue';
import type { VariablesSection } from './variablesForm';

// Collection or environment file the file editor edits; null when closed.
export const useEnvironmentFileEditorStore = defineStore('environmentFileEditor', () => {
  const file = ref<string | null>(null);
  /** The section the editor opens on. */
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
