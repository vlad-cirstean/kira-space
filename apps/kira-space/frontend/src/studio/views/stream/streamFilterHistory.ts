import { newUuid } from '@shared/ids';
import { defineStore } from 'pinia';
import { reactive } from 'vue';

// Mirrors views/shared/FilterHistoryMenu.vue's shape (recency order, pinned exempt from the cap) but not its SQLite storage (main/storage/repos/filter-history.ts).
// Kafka's positioning filters are a browse convenience, so history is session-only and in-memory, like grid/search.ts's `searchState`.
export interface StreamFilterHistoryEntry {
  id: string;
  offset: string | null;
  /** Multiselect of partitions; empty means every partition, as KafkaStreamFilter's `partitions`. */
  partitions: number[];
  timestamp: string | null;
  pinned: boolean;
  usedAt: number;
}

interface StreamFilterInput {
  offset: string | null;
  partitions: number[];
  timestamp: string | null;
}

type StreamFilterEntryLike = Pick<StreamFilterHistoryEntry, 'offset' | 'partitions' | 'timestamp'>;

const HISTORY_LIMIT = 20;

export const useStreamFilterHistoryStore = defineStore('streamFilterHistory', () => {
  // Keyed by connectionId+path, not tabId: tabs on the same topic/queue share one history, as the SQL grid's filter_history.
  const store = reactive(new Map<string, StreamFilterHistoryEntry[]>());

  function storeKey(connectionId: string, path: string): string {
    return `${connectionId}\0${path}`;
  }

  function isEmpty(filter: StreamFilterInput): boolean {
    return filter.offset === null && filter.partitions.length === 0 && filter.timestamp === null;
  }

  function samePartitions(a: number[], b: number[]): boolean {
    if (a.length !== b.length) return false;
    const as = [...a].sort((x, y) => x - y);
    const bs = [...b].sort((x, y) => x - y);
    return as.every((v, i) => v === bs[i]);
  }

  function sameFilter(a: StreamFilterInput, b: StreamFilterEntryLike): boolean {
    return (
      a.offset === b.offset &&
      samePartitions(a.partitions, b.partitions) &&
      a.timestamp === b.timestamp
    );
  }

  /** A cleared filter is not history; mirrors the fully-null early return in main/storage/repos/filter-history.ts. */
  function recordStreamFilterUse(
    connectionId: string,
    path: string,
    filter: StreamFilterInput,
  ): void {
    if (isEmpty(filter)) return;
    const key = storeKey(connectionId, path);
    const existing = store.get(key) ?? [];
    // Re-applying a filter moves it to the top instead of duplicating it, as the SQL grid's recordFilterUse.
    const prior = existing.find((e) => sameFilter(filter, e));
    const deduped = existing.filter((e) => !sameFilter(filter, e));
    // Keeps the pin: re-applying a pinned filter must not let it age out of the cap.
    deduped.unshift({
      id: newUuid(),
      ...filter,
      pinned: prior?.pinned ?? false,
      usedAt: Date.now(),
    });

    const pinned = deduped.filter((e) => e.pinned);
    const rest = deduped
      .filter((e) => !e.pinned)
      .slice(0, Math.max(0, HISTORY_LIMIT - pinned.length));
    store.set(key, [...pinned, ...rest]);
  }

  function listStreamFilterHistory(connectionId: string, path: string): StreamFilterHistoryEntry[] {
    return store.get(storeKey(connectionId, path)) ?? [];
  }

  function toggleStreamFilterHistoryPin(connectionId: string, path: string, id: string): void {
    const entry = store.get(storeKey(connectionId, path))?.find((e) => e.id === id);
    if (entry) entry.pinned = !entry.pinned;
  }

  function deleteStreamFilterHistoryEntry(connectionId: string, path: string, id: string): void {
    const key = storeKey(connectionId, path);
    const list = store.get(key);
    if (!list) return;
    store.set(
      key,
      list.filter((e) => e.id !== id),
    );
  }

  return {
    recordStreamFilterUse,
    listStreamFilterHistory,
    toggleStreamFilterHistoryPin,
    deleteStreamFilterHistoryEntry,
  };
});
