import { defineStore } from 'pinia';
import { ref } from 'vue';

export type FilesMode = 'files' | 'search';

interface TaskFilesView {
  branchId: string;
  mode: FilesMode;
  filter: string;
}

// In memory only; one window shows one task. Search results live in useAdeFileSearchStore, file
// lists in TanStack Query.
export const useAdeFilesUiStore = defineStore('adeFilesUi', () => {
  const view = ref<TaskFilesView>({ branchId: '', mode: 'files', filter: '' });
  /** Per branch: expanded directories, set by the user's toggles; absent means all collapsed. */
  const expanded = ref<Record<string, Set<string>>>({});
  const selected = ref<Record<string, string | null>>({});
  const openFile = ref<Record<string, string | null>>({});
  const reading = ref<Record<string, boolean>>({});
  const launchError = ref<Record<string, string>>({});

  function patch(p: Partial<TaskFilesView>): void {
    view.value = { ...view.value, ...p };
  }

  const expandedOf = (branchId: string): Set<string> | undefined => expanded.value[branchId];
  function toggleDir(branchId: string, path: string): void {
    const set = expanded.value[branchId] ?? new Set<string>();
    if (set.has(path)) set.delete(path);
    else set.add(path);
    expanded.value[branchId] = set;
  }

  return {
    view,
    expanded,
    selected,
    openFile,
    reading,
    launchError,
    patch,
    expandedOf,
    toggleDir,
  };
});
