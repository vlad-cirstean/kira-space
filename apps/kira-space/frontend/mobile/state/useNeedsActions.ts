import { useAsyncAction } from '@workbench/behaviour/asyncAction';
import { storeToRefs } from 'pinia';
import { computed, ref } from 'vue';
import { useRouter } from 'vue-router';
import { useAuthStore } from './auth';
import { newIntentKey, useAdeWrites } from './useAdeWrites';

/** Reply and take-over state for a needs item: Need you and the task detail show the same two. */
export function useNeedsActions() {
  const { permissions } = storeToRefs(useAuthStore());
  const writes = useAdeWrites();
  const router = useRouter();

  const replying = ref<{ sessionId: string; context: string } | null>(null);
  const takingOver = ref<{ sessionId: string; what: string } | null>(null);
  let takeOverKey = newIntentKey();
  const takingOverAction = useAsyncAction(async (target: { sessionId: string }) => {
    const launch = await writes.takeOver.mutateAsync({
      sessionId: target.sessionId,
      key: takeOverKey,
    });
    takingOver.value = null;
    void router.push({ name: 'terminal', params: { sessionId: launch.sessionId } });
  });
  const takeOverError = computed(() => takingOverAction.error.value ?? '');
  const canReply = computed(() => permissions.value.agentInput);

  function askTakeOver(sessionId: string, what: string): void {
    takingOverAction.reset();
    takeOverKey = newIntentKey();
    takingOver.value = { sessionId, what };
  }

  async function confirmTakeOver(): Promise<void> {
    const target = takingOver.value;
    if (!target) return;
    await takingOverAction.run(target);
  }

  return {
    replying,
    takingOver,
    takeOverError,
    takeOverPending: writes.takeOver.isPending,
    canReply,
    askTakeOver,
    confirmTakeOver,
  };
}
