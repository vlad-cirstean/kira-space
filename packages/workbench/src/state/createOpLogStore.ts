import type { OpLogRecord } from '@shared/domain/ops';
import { defineStore } from 'pinia';
import { computed, markRaw, reactive, toRefs } from 'vue';
import { usePersistedState } from '../behaviour/persisted';
import { logError } from '../bridge/log';

const MAX_RECORDS = 500;
const MAX_BACKGROUND = 300;
const HYDRATE_LIMIT = 200;

// Hydrate/subscribe/filter logic of an op log, generic over the record type. `control` wraps the
// app's bound bridge call; `searchText` is the one filter extra (the connection-name match). Lives
// in the package because oplogHydrateRace/oplogMarkRaw/oplogLanes specs drive it with a fake control.
export interface OpLogControl<R extends OpLogRecord> {
  recent(limit: number): Promise<R[]>;
  onUpdate(cb: (record: R) => void): () => void;
  /** Coalesced pushes (Space's background reads); each record applies like an update. */
  onBatch?(cb: (records: R[]) => void): () => void;
  cancel(id: string): Promise<void>;
}

/** The panel's one filter: status tab, then the free text over command, kind, error and `extra`. */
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
  /** Value the facet dropdown filters on (module; a database op: its connection). */
  facet?: (record: R) => string;
}

export function createOpLogStore<R extends OpLogRecord>(options: OpLogStoreOptions<R>) {
  const { control, searchText, background, facet } = options;

  return defineStore('opLog', () => {
    // Vue's `reactive<T>` return type recomputes a structurally-equal but nominally different type
    // for a generic `R`; this cast restores the plain type with no runtime change (as
    // createTabsStore.ts).
    const state = reactive({
      records: [] as R[], // newest first
      filterText: '',
      statusFilter: 'all' as 'all' | 'running' | 'error',
      // Selected facet values; empty means all.
      facetValues: [] as string[],
      // False until the first snapshot lands (or fails): the panel shows a loading skeleton.
      hydrated: false,
      // Rows derived from other stores (automation runs) older than this stay hidden after Clear.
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

    // Shared by the live path and hydrateOps' buffer replay: a 'running' row replaced by its
    // finished self, or a new op unshifted newest-first.
    function applyUpdate(records: R[], raw: R): void {
      const idx = records.findIndex((r) => r.id === raw.id);
      if (idx >= 0) {
        records[idx] = raw;
      } else {
        records.unshift(raw);
        trimLane(records, background?.(raw) ?? false);
      }
    }

    // Drops the oldest row of the lane the new record joined.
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
      // markRaw marks these immutable wire records so Vue never wraps them: every op emits
      // op:start then op:end, each running an O(500) findIndex over this deep-reactive array, and a
      // plain object read from reactive state becomes a nested proxy, so each comparison was a trap.
      // Now every `.id`/`.status` read is a plain property read.
      //
      // Subscribe BEFORE the opsRecent await: an op that started and finished in that gap would
      // leave a permanently 'running' row in the snapshot. Updates arriving before the snapshot
      // lands are buffered by id (a start-then-finish pair collapses to its final state) instead of
      // touching state.records, then replayed in arrival order over the snapshot, matching
      // applyUpdate's newest-first unshift for an id the snapshot lacked. `live` then flips the
      // handler to apply live.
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

      // A rejected snapshot still flips to live: without it the buffer grows forever and no live
      // update ever applies. The caller still sees the failure.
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

    // Clears this window's list only — the clear-hint prop states the retention story.
    function clearOps(): void {
      state.records = [];
      state.clearedAt = Date.now();
    }

    function resetFilters(): void {
      state.filterText = '';
      state.statusFilter = 'all';
      state.facetValues = [];
    }

    /** True when the facet filter lets `value` through; for rows the wrapper merges in itself. */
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
