import { defineStore } from 'pinia';
import { ref } from 'vue';

/** Which task's host allowlist editor is open; the launch menu opens it, the shell mounts it. */
export const useAdeSandboxStore = defineStore('adeSandbox', () => {
  const hostsTaskId = ref<string | null>(null);

  function editHosts(taskId: string): void {
    hostsTaskId.value = taskId;
  }

  function close(): void {
    hostsTaskId.value = null;
  }

  return { hostsTaskId, editHosts, close };
});
