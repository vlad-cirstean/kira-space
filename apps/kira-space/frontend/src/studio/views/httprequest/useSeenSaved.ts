import type { GrpcSavedRequest, HttpSavedRequest } from '@shared/domain/collections';
import { type Ref, shallowRef, watch } from 'vue';
import { usePublishSeenSaved } from '../../api/state/tabClose';

// The saved request a tab last synced with, sent with Save as its guard. It follows the saved row while the tab has no unsaved edit (or once a save made them equal);
// an edit open when another window saves keeps the older value, so Save asks before overwriting.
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
