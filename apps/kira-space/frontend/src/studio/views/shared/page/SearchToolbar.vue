<script setup lang="ts" generic="M extends { row: number }">
import TooltipIconButton from '@theme/components/TooltipIconButton.vue';
import { type MessageKey, t } from '@theme/i18n';
import CatalogText from '@theme/i18n/CatalogText.vue';
import { formatCount } from '@workbench/behaviour/format';
import { errorText } from '@workbench/bridge/codedError';
import FindBar from '@workbench/components/FindBar.vue';
import SearchOptionToggles from '@workbench/components/SearchOptionToggles.vue';
import ToolbarSeparator from '@workbench/components/ToolbarSeparator.vue';
import { computed, onMounted, onUnmounted, ref, watch } from 'vue';
import type { SearchHandle } from './scan';
import type { PageSearchApi } from './search';
import { type FindInput, usePageSearchFilterStore } from './searchFilter';

// Shared by the grid, document and key-value views (testidPrefix '', 'document-', 'keyvalue-'):
// a chunked scan over the loaded rows on the workbench `FindBar` shell.
const props = defineProps<{
  tabId: string;
  testidPrefix: string;
  kind: 'rows' | 'documents';
  api: PageSearchApi<M>;
  /** Live read of the owner's open flag: at unmount the parent's `v-if` has flipped but this
   *  component's props are stale, so a boolean prop would still read true. */
  isOpen: () => boolean;
  /** The grid's mask preview state; `undefined` for documents/keyvalue (no masking). Search always scans stored
   *  values; this only controls the one-line note. */
  maskPreviewOn?: boolean;
}>();

const emit = defineEmits<{ goToMatch: [match: M]; close: [] }>();

const pageSearchFilterStore = usePageSearchFilterStore();

// `api.pageVersion.n` is the explicit dependency — the page stores read a plain,
// non-reactive Map.
const loadedRowCount = computed(() => {
  void props.api.pageVersion.n;
  return props.api.loadedRowCount(props.tabId);
});

// The scope label gains a filtered form ("showing N of M loaded …") whenever the toggle
// is on and a scan has completed.
const filtering = computed(() => pageSearchFilterStore.isSearchFiltering(props.tabId));
const filteredRowCount = computed(() => props.api.matchedRows(props.tabId)?.length ?? null);

const scopeKey = computed<MessageKey>(() =>
  props.kind === 'documents'
    ? 'studio.search.scopeDocuments.status'
    : 'studio.search.scopeRows.status',
);
const scopeFilteredKey = computed<MessageKey>(() =>
  props.kind === 'documents'
    ? 'studio.search.scopeFilteredDocuments.status'
    : 'studio.search.scopeFilteredRows.status',
);

function toggleFilter(): void {
  pageSearchFilterStore.setSearchFiltering(props.tabId, !filtering.value);
}

// Inputs live in the store so a tab switch (which unmounts this bar) restores them.
function findField<K extends keyof FindInput>(key: K) {
  return computed<FindInput[K]>({
    get: () => pageSearchFilterStore.findInput(props.tabId)[key],
    set: (v) => pageSearchFilterStore.setFindInput(props.tabId, { [key]: v }),
  });
}
const query = findField('query');
const matchCase = findField('matchCase');
const wholeWord = findField('wholeWord');
const regex = findField('regex');
const errorMessage = ref<string | null>(null);
const scanning = ref(false);
const foundSoFar = ref(0);

let handle: SearchHandle<M> | null = null;

const entry = computed(() => props.api.searchState[props.tabId]);

// autoScroll is false for the page-replaced re-scan: jumping the viewport because a
// background refresh landed would move the page under the user's hands, unlike a query edit
// which is the user's own action and should jump to the first hit immediately.
function startSearch(autoScroll = true): void {
  handle?.cancel();
  errorMessage.value = null;
  if (query.value === '') {
    props.api.clearSearchState(props.tabId);
    handle = null;
    return;
  }
  scanning.value = true;
  foundSoFar.value = 0;
  // `runChunkedScan`'s `done` resolves with partial matches on cancel, but a superseded scan resolves a frame later,
  // after `startSearch` replaced `handle`. Testing `thisHandle` identity in onProgress and `.then` stops a stale tick
  // from touching `searchState`/`scanning`, including after close()/unmount.
  let thisHandle: SearchHandle<M>;
  try {
    thisHandle = props.api.runSearch(
      props.tabId,
      {
        text: query.value,
        matchCase: matchCase.value,
        wholeWord: wholeWord.value,
        regex: regex.value,
      },
      // Every tick, the priority pre-scan included, publishes into searchState so highlighting updates mid-scan.
      // `pending: true` tells matchedRows() not to filter yet.
      (found, rowsScanned, _totalRows, soFar) => {
        if (handle !== thisHandle) return;
        foundSoFar.value = found;
        // `rowsScanned === 0` marks scan.ts's priority tick. Its `soFar` is a different array than the main pass's
        // `matches`, so reset the index there; later ticks are append-only and ascending.
        const previousIndex = props.api.searchState[props.tabId]?.index ?? -1;
        const index = rowsScanned === 0 ? -1 : previousIndex;
        // Publish `soFar` by reference, not a per-frame copy of up to MAX_SCAN_MATCHES entries: runChunkedScan only
        // appends and consumers treat it as read-only (`readonly M[]` in scan.ts).
        props.api.searchState[props.tabId] = { matches: soFar as M[], index, pending: true, found };
      },
    );
  } catch (err) {
    // An invalid regex is reported inline, never thrown into an unhandled rejection.
    errorMessage.value = errorText(err);
    scanning.value = false;
    return;
  }
  // Seeded after runSearch starts a scan, not earlier: a synchronous regex error would clear a valid previous match
  // set. Without a priority window (keyvalue) no tick has `rowsScanned` 0 to reset `previousIndex`.
  props.api.searchState[props.tabId] = { matches: [], index: -1, pending: true, found: 0 };
  handle = thisHandle;
  thisHandle.done.then(({ matches, found, matchedRows }) => {
    if (handle !== thisHandle) return;
    scanning.value = false;
    // A match navigated to mid-scan survives the scan finishing. During the main pass `soFar` is the final ascending
    // `matches`, so an index identifies the same match; autoScroll fires only if the user never navigated.
    const navigatedIndex = props.api.searchState[props.tabId]?.index ?? -1;
    const navigated = navigatedIndex >= 0 && navigatedIndex < matches.length;
    const index = navigated ? navigatedIndex : matches.length > 0 ? 0 : -1;
    const page = props.api.pageOf?.(props.tabId);
    props.api.searchState[props.tabId] = {
      matches,
      index,
      found,
      matchedRows,
      ...(page && typeof page === 'object' ? { page: new WeakRef(page) } : {}),
    };
    if (autoScroll && !navigated && matches.length > 0) emit('goToMatch', matches[0]);
  });
}

// useFindBar debounces the query run (TIMING.search); toggles stay immediate (one deliberate click). `closed` drops a
// debounced run landing after close.
let closed = false;
function onQuery(): void {
  if (!closed) startSearch();
}
watch([matchCase, wholeWord, regex], () => startSearch());

// Paging, Fetch more, a page-size change, Refresh or a WHERE re-run all call
// setPage and bump pageVersion.n — without this, searchState[tabId].matches keeps pointing at
// rows from the page that's gone. Restarting the scan is the only way back to a consistent match
// list; not auto-scrolling matches a fresh scan's own initial state.
watch(
  () => {
    const n = props.api.pageVersion.n;
    // Other tabs' loads and closes bump the shared counter; follow this tab's page identity when
    // the view supplies it.
    return props.api.pageOf ? props.api.pageOf(props.tabId) : n;
  },
  () => {
    if (query.value !== '') startSearch(false);
  },
);

// P2 R1: searchState is a shallowReactive record now (search.ts), so a nested `e.index = …`
// mutation on an already-read entry would no longer be tracked — every writer, this one included,
// replaces the whole entry, the same way startSearch's own onProgress/done callbacks above do.
function goNext(): void {
  const e = entry.value;
  if (!e || e.matches.length === 0) return;
  const index = (e.index + 1) % e.matches.length;
  props.api.searchState[props.tabId] = { ...e, index };
  emit('goToMatch', e.matches[index]);
}
function goPrev(): void {
  const e = entry.value;
  if (!e || e.matches.length === 0) return;
  const index = (e.index - 1 + e.matches.length) % e.matches.length;
  props.api.searchState[props.tabId] = { ...e, index };
  emit('goToMatch', e.matches[index]);
}

function close(): void {
  closed = true;
  handle?.cancel();
  handle = null;
  props.api.clearSearchState(props.tabId);
  // A closed toolbar must never leave rows hidden with no visible cause.
  pageSearchFilterStore.clearFind(props.tabId);
  emit('close');
}

// Remount after a tab switch: keep matches when the scan finished over the current page.
onMounted(() => {
  if (query.value === '') return;
  const e = entry.value;
  const current = props.api.pageOf?.(props.tabId);
  if (!e || e.pending || e.page?.deref() !== current) startSearch(false);
});

onUnmounted(() => {
  closed = true;
  handle?.cancel();
  handle = null;
  // Still open: a tab switch, not a close. Keep input, toggle and a finished scan.
  if (props.isOpen()) {
    if (props.api.searchState[props.tabId]?.pending) props.api.clearSearchState(props.tabId);
    return;
  }
  props.api.clearSearchState(props.tabId);
  // Cmd+F toggling the toolbar off unmounts this component without ever calling close()
  // above — the toggle must reset here too.
  pageSearchFilterStore.clearFind(props.tabId);
});
</script>

<template>
  <FindBar
    v-model="query"
    :position="entry ? entry.index + 1 : 0"
    :total="entry ? (entry.found ?? entry.matches.length) : 0"
    :invalid="!!errorMessage"
    :testid-prefix="`${testidPrefix}search-`"
    @query="onQuery"
    @next="goNext"
    @prev="goPrev"
    @close="close"
  >
    <template #options>
      <SearchOptionToggles
        v-model:match-case="matchCase"
        v-model:whole-word="wholeWord"
        v-model:regex="regex"
        :testid-prefix="`${testidPrefix}search-`"
      />
      <ToolbarSeparator />
      <TooltipIconButton
        icon="filter"
        :label="
          t(filtering ? 'studio.search.filteringRows.tooltip' : 'studio.search.filterRows.tooltip')
        "
        :aria-label="t('studio.search.filterRows.tooltip')"
        :pressed="filtering"
        :data-testid="`${testidPrefix}search-filter-rows`"
        @click="toggleFilter"
      />
      <ToolbarSeparator />
      <span class="text-kira-sm text-subtle" :data-testid="`${testidPrefix}search-scope`">
        <template v-if="filtering && filteredRowCount !== null">
          {{ t(scopeFilteredKey, { shown: formatCount(filteredRowCount), count: loadedRowCount }) }}
        </template>
        <template v-else>{{ t(scopeKey, { count: loadedRowCount }) }}</template>
      </span>
      <span
        v-if="maskPreviewOn"
        class="text-kira-sm text-subtle"
        :data-testid="`${testidPrefix}search-mask-note`"
      >
        {{ t('studio.search.maskNote.status') }}
      </span>
    </template>
    <template #count="{ text }">
      <span v-if="errorMessage" class="text-error" :data-testid="`${testidPrefix}search-error`">{{
        errorMessage
      }}</span>
      <template v-else-if="scanning">{{
        t('studio.search.scanning.loading', { count: foundSoFar })
      }}</template>
      <template v-else-if="entry && entry.matches.length > 0">
        <CatalogText k="common.matchPosition.status">
          <template #position><b class="font-data">{{ entry.index + 1 }}</b></template>
          <template #total
            ><b class="font-data">{{
              formatCount(entry.found ?? entry.matches.length)
            }}</b></template
          >
        </CatalogText>
        <span
          v-if="entry.found !== undefined && entry.found > entry.matches.length"
          :data-testid="`${testidPrefix}search-capped`"
        >
          {{ t('studio.search.capped.status', { count: entry.matches.length }) }}
        </span>
      </template>
      <template v-else>{{ text }}</template>
    </template>
  </FindBar>
</template>
