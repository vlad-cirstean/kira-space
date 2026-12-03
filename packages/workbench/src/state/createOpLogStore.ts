import type { OpLogRecord } from '@shared/domain/ops';
import { defineStore } from 'pinia';
import { computed, markRaw, reactive, toRefs } from 'vue';
import { usePersistedState } from '../behaviour/persisted';
import { logError } from '../bridge/log';

const MAX_RECORDS = 500;
const MAX_BACKGROUND = 300;
const HYDRATE_LIMIT = 200;

// Generic over the record type. `searchText` is the one filter extra. Lives in the package because
// oplog specs drive it with a fake control.
export interface OpLogControl<R extends OpLogRecord> {
  recent(limit: number): Promise<R[]>;
  onUpdate(cb: (record: R) => void): () => void;
  onBatch?(cb: (records: R[]) => void): () => void;
  cancel(id: string): Promise<void>;
}

export function opLogMatches(
  record: OpLogRecord,
  filterText: string,
  statusFilter: 'all' | 'running' | 'error',
  extra = '',
): boolean {
  if (statusFilter === 'running' && record.status !== 'running') return false;
  if (statusFilter === 'error' && record.status !== 'error') return false;
  const text = filterText.trim().toLowerCase();
  if (!text) return true;
  const haystack =
    `${record.command ?? ''} ${record.kind} ${record.error ?? ''} ${extra}`.toLowerCase();
  return haystack.includes(text);
}

export interface OpLogStoreOptions<R extends OpLogRecord> {
  control: OpLogControl<R>;
  /** Extra filter text per record, beyond command/kind/error. */
  searchText?: (record: R) => string;
  /** Marks high-volume records: a separate 300-row lane, hidden until `showBackground`. */
  background?: (record: R) => boolean;
  facet?: (record: R) => string;
}

export function createOpLogStore<R extends OpLogRecord>(options: OpLogStoreOptions<R>) {
  const { control, searchText, background, facet } = options;

  return defineStore('opLog', () => {
    // Vue's `reactive<T>` recomputes a different type for a generic `R`; this cast restores it (as
    // createTabsStore.ts).
    const state = reactive({
      records: [] as R[], // newest first
      filterText: '',
      statusFilter: 'all' as 'all' | 'running' | 'error',
      // Selected facet values; empty means all.
      facetValues: [] as string[],
      hydrated: false,
      // Rows from other stores older than this stay hidden after Clear.
      clearedAt: 0,
    }) as {
      records: R[];
      filterText: string;
      statusFilter: 'all' | 'running' | 'error';
      facetValues: string[];
      hydrated: boolean;
      clearedAt: number;
    };

    const showBackground = usePersistedState('kira.ops.showBackground', false);
    let unsubscribe: (() => void) | null = null;
    let unsubscribeBatch: (() => void) | null = null;

    function applyUpdate(records: R[], raw: R): void {
      const idx = records.findIndex((r) => r.id === raw.id);
      if (idx >= 0) {
        records[idx] = raw;
      } else {
        records.unshift(raw);
        trimLane(records, background?.(raw) ?? false);
      }
    }

    function trimLane(records: R[], isBackground: boolean): void {
      const cap = isBackground ? MAX_BACKGROUND : MAX_RECORDS;
      let count = 0;
      for (let i = 0; i < records.length; i++) {
        if ((background?.(records[i] as R) ?? false) !== isBackground) continue;
        if (++count > cap) {
          records.splice(i, 1);
          return;
        }
      }
    }

    async function hydrateOps(): Promise<void> {
      // markRaw: each comparison on a nested proxy was a trap. Subscribe BEFORE the opsRecent
      // await, or an op finishing in the gap leaves a permanent 'running' row; early updates buffer
      // by id, then replay over the snapshot.
      let live = false;
      const buffered = new Map<string, R>();
      unsubscribe?.();
      unsubscribeBatch?.();
      const receive = (record: R): void => {
        const raw = markRaw(record);
        if (!live) {
          buffered.set(raw.id, raw);
          return;
        }
        applyUpdate(state.records, raw);
      };
      unsubscribe = control.onUpdate(receive);
      unsubscribeBatch =
        control.onBatch?.((records) => {
          for (const record of records) receive(record);
        }) ?? null;

      // A rejected snapshot still flips to live, or the buffer grows forever and no live update
      // applies.
      let records: R[] = [];
      let failure: unknown;
      try {
        records = (await control.recent(HYDRATE_LIMIT)).map((r) => markRaw(r));
      } catch (err) {
        failure = err;
      }
      for (const raw of buffered.values()) applyUpdate(records, raw);
      state.records = records;
      live = true;
      state.hydrated = true;
      if (failure !== undefined) throw failure;
    }

    function clearOps(): void {
      state.records = [];
      state.clearedAt = Date.now();
    }

    function resetFilters(): void {
      state.filterText = '';
      state.statusFilter = 'all';
      state.facetValues = [];
    }

    function facetAllows(value: string): boolean {
      return state.facetValues.length === 0 || state.facetValues.includes(value);
    }

    async function cancelOp(id: string): Promise<void> {
      try {
        await control.cancel(id);
      } catch (err) {
        logError('opLog', 'cancel failed', err);
      }
    }

    const visibleOps = computed<R[]>(() => {
      return state.records.filter((record) => {
        if (background?.(record) && !showBackground.value) return false;
        if (facet && !facetAllows(facet(record))) return false;
        return opLogMatches(
          record,
          state.filterText,
          state.statusFilter,
          searchText?.(record) ?? '',
        );
      });
    });

    const runningCount = computed(
      () =>
        state.records.filter((record) => record.status === 'running' && !background?.(record))
          .length,
    );

    const backgroundCount = computed(
      () => state.records.filter((record) => background?.(record) ?? false).length,
    );

    return {
      ...toRefs(state),
      showBackground,
      hydrateOps,
      clearOps,
      resetFilters,
      facetAllows,
      backgroundCount,
      cancelOp,
      visibleOps,
      runningCount,
    };
  });
}
