import { useMutationState } from '@tanstack/vue-query';
import { createSharedComposable } from '@vueuse/core';
import { computed } from 'vue';
import {
  openReviewWindowKey,
  useOpenReviewWindow,
  useSetPlan,
  useShelveTask,
  useUpdateTask,
} from '../queries';

/** Task writes every card, menu and button shares, one mutation observer each; pending state is in
 * `adeOps`, except the opless review window. */
function buildTaskWrites() {
  const setPlan = useSetPlan();
  const shelve = useShelveTask();
  const update = useUpdateTask();
  const openReview = useOpenReviewWindow();
  const reviewVariables = useMutationState({
    filters: { mutationKey: openReviewWindowKey, status: 'pending' },
    select: (m) => (m.state.variables as { branchId: string } | undefined)?.branchId ?? '',
  });
  /** Branches whose review window is opening now. */
  const reviewPending = computed(() => new Set(reviewVariables.value));
  return {
    setPlan,
    shelve,
    update,
    openReview,
    reviewPending,
  };
}

export const useTaskWrites = createSharedComposable(buildTaskWrites);
