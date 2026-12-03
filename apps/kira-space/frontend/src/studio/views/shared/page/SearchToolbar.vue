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

// Shared by grid, document and key-value views: chunked scan over loaded rows on the `FindBar`
// shell.
const props = defineProps<{
  tabId: string;
  testidPrefix: string;
  kind: 'rows' | 'documents';
  api: PageSearchApi<M>;
  /** Live read of the owner's open flag: at unmount a boolean prop would still read true. */
  isOpen: () => boolean;
  /** Grid mask preview state, undefined without masking; search always scans stored values. */
  maskPreviewOn?: boolean;
}>();

const emit = defineEmits<{ goToMatch: [match: M]; close: [] }>();

const pageSearchFilterStore = usePageSearchFilterStore();

// `api.pageVersion.n` is the explicit dependency: page stores read a non-reactive Map.
const loadedRowCount = computed(() => {
  void props.api.pageVersion.n;
  return props.api.loadedRowCount(props.tabId);
});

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

// Inputs live in the store so a tab switch restores them.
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

// autoScroll is false for page-replaced re-scans: a background refresh must not move the viewport;
// a query edit jumps to the first hit.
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
  // A cancelled scan resolves a frame later with partial matches; the `thisHandle` identity check
  // stops stale ticks touching state.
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
      // Every tick, priority pre-scan included, publishes to searchState; `pending: true` tells
      // matchedRows() not to filter yet.
      (found, rowsScanned, _totalRows, soFar) => {
        if (handle !== thisHandle) return;
        foundSoFar.value = found;
        // `rowsScanned === 0` marks the priority tick, whose `soFar` is a different array: reset
        // the index there.
        const previousIndex = props.api.searchState[props.tabId]?.index ?? -1;
        const index = rowsScanned === 0 ? -1 : previousIndex;
        // Publish `soFar` by reference, not a per-frame copy: scans only append and consumers treat
        // it read-only.
        props.api.searchState[props.tabId] = { matches: soFar as M[], index, pending: true, found };
      },
    );
  } catch (err) {
    // Report an invalid regex inline, never as an unhandled rejection.
    errorMessage.value = errorText(err);
    scanning.value = false;
    return;
  }
  // Seed after runSearch starts a scan: a synchronous regex error would clear a valid match set.
  props.api.searchState[props.tabId] = { matches: [], index: -1, pending: true, found: 0 };
  handle = thisHandle;
  thisHandle.done.then(({ matches, found, matchedRows }) => {
    if (handle !== thisHandle) return;
    scanning.value = false;
    // A match navigated to mid-scan survives the scan finishing; autoScroll fires only if the user
    // never navigated.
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

// useFindBar debounces the query run; toggles stay immediate. `closed` drops a debounced run
// landing after close.
let closed = false;
function onQuery(): void {
  if (!closed) startSearch();
}
watch([matchCase, wholeWord, regex], () => startSearch());

// Paging, page-size change, Refresh and WHERE re-run leave `matches` on a gone page: restart the
// scan without auto-scroll.
watch(
  () => {
    const n = props.api.pageVersion.n;
    // Other tabs' loads bump the shared counter; follow this tab's page identity when supplied.
    return props.api.pageOf ? props.api.pageOf(props.tabId) : n;
  },
  () => {
    if (query.value !== '') startSearch(false);
  },
);

// `searchState` is shallowReactive: nested mutation goes untracked, so replace the whole entry.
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
  // A closed toolbar must never leave rows hidden without a visible cause.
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
  // Tab switch, not close: keep input, toggles and a finished scan.
  if (props.isOpen()) {
    if (props.api.searchState[props.tabId]?.pending) props.api.clearSearchState(props.tabId);
    return;
  }
  props.api.clearSearchState(props.tabId);
  // Cmd+F toggling the toolbar off unmounts without close(): reset here too.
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
