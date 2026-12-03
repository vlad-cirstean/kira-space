<script setup lang="ts">
import { httpMethodToken } from '@shared/domain/http';
import { HISTORY_PER_SCOPE_LIMIT, type ResponseHistoryEntry } from '@shared/domain/responseHistory';
import CodiconIcon from '@theme/CodiconIcon.vue';
import EmptyState from '@theme/components/EmptyState.vue';
import SearchField from '@theme/components/SearchField.vue';
import TooltipIconButton from '@theme/components/TooltipIconButton.vue';
import TruncatedText from '@theme/components/TruncatedText.vue';
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { Badge } from '@theme/components/ui/badge';
import { Button } from '@theme/components/ui/button';
import { Checkbox } from '@theme/components/ui/checkbox';
import { joinSentences, t } from '@theme/i18n';
import { ICON } from '@theme/icons';
import { rowMeta, rowVariants } from '@theme/lib/rowVariants';
import { cn } from '@theme/lib/utils';
import { methodTextClass } from '@theme/methodColor';
import { formatBytes, formatDuration, formatRelative } from '@workbench/behaviour/format';
import { useListNavigation } from '@workbench/behaviour/listNavigation';
import { matchesQuery } from '@workbench/behaviour/match';
import RelativeTime from '@workbench/components/RelativeTime.vue';
import ViewToolbar from '@workbench/components/ViewToolbar.vue';
import { useConfirmDialogStore } from '@workbench/state/confirmDialog';
import { computed, ref } from 'vue';
import type { HttpRequestTabRecord } from '../../../state/tabDomain';
import { patchHttpRequestTabState } from '../../api/tabs';
import HttpStatusBadge from '../../components/HttpStatusBadge.vue';
import { useTabIncognitoStore } from '../../state/tabIncognito';
import { useHttpHistoryList, useHttpHistoryStore, useHttpHistoryViewing } from './history';

// One row per response, capped at HISTORY_PER_SCOPE_LIMIT, so no VirtualList/TreeHost.
const confirmDialogStore = useConfirmDialogStore();
const tabIncognitoStore = useTabIncognitoStore();
const httpHistoryStore = useHttpHistoryStore();
const props = defineProps<{ tab: HttpRequestTabRecord }>();
const emit = defineEmits<{ compare: [ids: [string, string]] }>();

const { query: listQuery, entries } = useHttpHistoryList(() => props.tab);
const { viewingId, error: snapshotError } = useHttpHistoryViewing(() => props.tab.id);
const ui = computed(() => httpHistoryStore.ui[props.tab.id]);
const selected = computed(() => ui.value?.selected ?? []);
const errorMessage = computed(
  () =>
    ui.value?.actionError ?? listQuery.error.value?.message ?? snapshotError.value?.message ?? null,
);
const isScratch = computed(() => !props.tab.state.itemId);
// With nothing recorded historyList returns the empty set; this note explains the silence.
const incognito = computed(() => tabIncognitoStore.isIncognito(props.tab.id));
const emptyDescription = computed(() => {
  if (incognito.value) return t('studio.http.history.incognito.description');
  const hint = t('studio.http.history.recordHint.description');
  return isScratch.value
    ? joinSentences(hint, t('studio.http.history.scratchHint.description'))
    : hint;
});
// The list is at most HISTORY_PER_SCOPE_LIMIT (Record's trim), so full is this predicate, not a stored eviction count.
// Not filtered: the note describes what is stored, not what is shown.
const atCap = computed(() => entries.value.length >= HISTORY_PER_SCOPE_LIMIT);

// Matches method, URL, status text or environment name, the fields on screen in each row.
const filterQuery = computed({
  get: () => ui.value?.filterQuery ?? '',
  set: (v: string) => httpHistoryStore.setFilterQuery(props.tab.id, v),
});
const isFiltered = computed(() => filterQuery.value.trim() !== '');
const filteredEntries = computed<ResponseHistoryEntry[]>(() => {
  const q = filterQuery.value;
  return entries.value.filter(
    (e) =>
      matchesQuery(e.method, q) ||
      matchesQuery(e.url, q) ||
      matchesQuery(e.statusText, q) ||
      matchesQuery(String(e.status), q) ||
      matchesQuery(e.environment, q),
  );
});

/** URL shows on a second line only when it differs from the row visibly above (`filteredEntries` index, not `entries`). */
function showUrl(i: number): boolean {
  return i === 0 || filteredEntries.value[i - 1]?.url !== filteredEntries.value[i]?.url;
}

// Click swaps the whole response pane back to Body; otherwise the user keeps staring at the list with no sign anything happened.
function onRowClick(id: string): void {
  void httpHistoryStore.viewHistoryEntry(props.tab.id, id);
  patchHttpRequestTabState(props.tab.id, { responsePane: 'body' });
}

// List navigation claims Enter and arrows; Space mirrors a click. Nested controls stay their own tab stops.
function onRowKeydown(e: KeyboardEvent, id: string): void {
  if (e.key !== ' ' || e.target !== e.currentTarget) return;
  e.preventDefault();
  onRowClick(id);
}

const listEl = ref<HTMLElement | null>(null);
const activeKey = ref<string | null>(null);
const nav = useListNavigation<{ id: string }>({
  container: listEl,
  items: () => filteredEntries.value,
  key: (entry) => entry.id,
  activeKey,
  onSelect: (entry) => onRowClick(entry.id),
});

function onToggle(id: string): void {
  httpHistoryStore.toggleSelected(props.tab.id, id);
}

function onDelete(id: string): void {
  void httpHistoryStore.deleteHistoryEntry(props.tab.id, id);
}

function onCompare(): void {
  const [a, b] = selected.value;
  if (a && b) emit('compare', [a, b]);
}

async function onClear(): Promise<void> {
  const ok = await confirmDialogStore.confirm({
    title: t('studio.http.history.clearConfirm.title'),
    message: joinSentences(
      t('studio.http.history.clearConfirm.body'),
      t('common.confirm.irreversible.body'),
    ),
    confirmLabel: t('common.action.clear.label'),
    tone: 'danger',
  });
  if (ok) await httpHistoryStore.clearHistory(props.tab.id);
}
</script>

<template>
  <div class="flex flex-1 min-h-0 flex-col" data-testid="http-history-list">
    <ViewToolbar>
      <span class="text-kira-sm text-subtle">{{
        t('studio.http.history.count.status', { count: entries.length })
      }}</span>
      <span class="ml-auto" />
      <Button
        variant="toolbar"
        size="kira"
        :disabled="selected.length !== 2"
        data-testid="http-history-compare"
        @click="onCompare"
        ><CodiconIcon name="diff" :size="13" />
        {{ t('studio.http.history.compare.label') }}
      </Button>
      <Button
        variant="toolbar"
        size="kira"
        :disabled="entries.length === 0"
        data-testid="http-history-clear"
        @click="onClear"
      >
        <CodiconIcon :name="ICON.clearAll" :size="13" />
        {{ t('common.action.clearHistory.label') }}
      </Button>
    </ViewToolbar>
    <Alert v-if="errorMessage" variant="error" data-testid="http-history-error">
      <AlertDescription>{{ errorMessage }}</AlertDescription>
    </Alert>

    <EmptyState
      v-if="entries.length === 0"
      data-testid="http-history-empty"
      :icon="ICON.history"
      :title="t('studio.http.history.empty')"
      :description="emptyDescription"
    />

    <template v-else>
      <SearchField
        v-model="filterQuery"
        :placeholder="t('studio.common.filterHistory.placeholder')"
        data-testid="http-history-filter"
      />
      <EmptyState
        v-if="isFiltered && filteredEntries.length === 0"
        data-testid="http-history-filter-empty"
        :icon="ICON.search"
        :title="t('common.state.noMatches.empty')"
      />
    </template>

    <div
      v-if="entries.length > 0 && filteredEntries.length > 0"
      class="flex flex-1 min-h-0 flex-col overflow-auto"
      ref="listEl"
      role="listbox"
      :aria-label="t('studio.http.history.list.aria')"
    >
      <div
        v-for="(entry, i) in filteredEntries"
        :key="entry.id"
        :class="cn(rowVariants({ layout: 'double', selected: entry.id === viewingId }))"
        data-testid="http-history-row"
        role="option"
        v-bind="nav.rowProps(entry.id)"
        :tabindex="nav.tabindexFor(entry.id)"
        :aria-selected="entry.id === viewingId"
        @click="onRowClick(entry.id)"
        @keydown="onRowKeydown($event, entry.id)"
      >
        <Checkbox
          :aria-label="
            t('common.action.selectItem.aria', {
              name: `${entry.method} ${formatRelative(entry.sentAt)}`,
            })
          "
          data-testid="http-history-checkbox"
          :model-value="selected.includes(entry.id)"
          :disabled="!selected.includes(entry.id) && selected.length >= 2"
          @click.stop
          @update:model-value="onToggle(entry.id)"
        />
        <div class="flex min-w-0 flex-1 flex-col gap-0.5">
          <div class="flex items-center gap-1">
            <span :class="[rowMeta, 'min-w-16']"><RelativeTime :at="entry.sentAt" /></span>
            <Badge data variant="chip" :class="methodTextClass(httpMethodToken(entry.method))">{{
              entry.method
            }}</Badge>
            <HttpStatusBadge
              :status="entry.status"
              :status-text="entry.statusText"
              data-testid="http-history-status-chip"
            />
            <span :class="rowMeta">{{ formatDuration(entry.elapsedMs) }}</span>
            <span :class="rowMeta">{{ formatBytes(entry.bodyBytes) }}</span>
            <span v-if="entry.environment" :class="rowMeta">{{ entry.environment }}</span>
            <span class="ml-auto" />
            <TooltipIconButton
              :icon="ICON.delete"
              :label="t('common.action.delete.label')"
              data-testid="http-history-delete"
              @click.stop="onDelete(entry.id)"
            />
          </div>
          <div v-if="showUrl(i)" class="min-w-0 text-kira-sm text-subtle">
            <TruncatedText :text="entry.url" />
          </div>
        </div>
      </div>
    </div>

    <div
      v-if="atCap"
      class="text-kira-sm text-subtle shrink-0 px-1.5 py-1"
      data-testid="http-history-cap-note"
    >
      {{ t('studio.http.history.capNote.hint', { limit: HISTORY_PER_SCOPE_LIMIT }) }}
    </div>
    <!-- Hover and is-viewing share one background, so one ternary; http-history-row is the testid. -->
  </div>
</template>
