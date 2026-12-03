import { defineStore } from 'pinia';
import { ref } from 'vue';

// Set once at boot (main.ts); a window with a task is its Files window.
export const useAdeFilesWindowStore = defineStore('adeFilesWindow', () => {
  const taskId = ref<string | null>(null);
  return { taskId };
});
