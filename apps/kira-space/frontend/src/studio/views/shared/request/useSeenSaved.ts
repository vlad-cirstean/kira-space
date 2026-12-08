import type { GrpcSavedRequest, HttpSavedRequest } from '@shared/domain/collections';
import { type Ref, shallowRef, watch } from 'vue';
import { usePublishSeenSaved } from '../../../api/state/tabClose';

// Saved request a tab last synced with, sent as Save guard. Follows the saved row while no unsaved
// edit exists; else keeps older.
export function useSeenSaved<T extends HttpSavedRequest | GrpcSavedRequest>(
  tabId: string,
  saved: Ref<T | null>,
  edited: (against: T | null) => boolean,
): Ref<T | null> {
  const seen = shallowRef(null) as Ref<T | null>;
  watch(
    saved,
    (next, prev) => {
      if (next === null) return;
      if (seen.value === null || !edited(prev ?? null) || !edited(next)) seen.value = next;
    },
    { immediate: true },
  );
  usePublishSeenSaved(() => tabId, seen);
  return seen;
}
