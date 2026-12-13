import { ref } from 'vue';

/** Reply state for a waiting agent: the task detail shows the sheet. */
export function useNeedsActions() {
  const replying = ref<{ sessionId: string; context: string } | null>(null);
  return { replying };
}
