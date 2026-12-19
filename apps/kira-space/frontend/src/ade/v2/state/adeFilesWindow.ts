import { defineStore } from 'pinia';
import { ref } from 'vue';
import type { FileOpen } from '../wire';

// Set once at boot (main.ts); a window with a branch row is its Files window. pendingOpen is the
// file the window opened for, taken by the file view on mount.
export const useAdeFilesWindowStore = defineStore('adeFilesWindow', () => {
  const taskId = ref<string | null>(null);
  const branchId = ref<string | null>(null);
  const pendingOpen = ref<FileOpen | null>(null);
  return { taskId, branchId, pendingOpen };
});
