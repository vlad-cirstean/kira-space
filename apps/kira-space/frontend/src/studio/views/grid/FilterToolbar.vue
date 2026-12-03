<script setup lang="ts">
import type { SortSpec } from '@shared/domain/queries';
import CodiconIcon from '@theme/CodiconIcon.vue';
import TextTooltip from '@theme/components/TextTooltip.vue';
import TooltipIconButton from '@theme/components/TooltipIconButton.vue';
import { Button } from '@theme/components/ui/button';
import { Popover, PopoverAnchor } from '@theme/components/ui/popover';
import { t } from '@theme/i18n';
import { ICON } from '@theme/icons';
import { fireAndForget } from '@workbench/bridge/fireAndForget';
import AutocompleteField from '@workbench/components/AutocompleteField.vue';
import { computed, ref, watch } from 'vue';
import type { DataTabRecord } from '../../../state/tabDomain';
import { control } from '../../bridge/control';
import { useConnectionsStore } from '../../state/connections';
import FilterHistoryMenu from '../shared/FilterHistoryMenu.vue';
import { identNeedsQuoting, quoteIdent, sqlDialectFor } from '../shared/sqlIdent';
import {
  orderByCandidates as buildOrderByCandidates,
  whereCandidates as buildWhereCandidates,
} from './filterCompletion';
import { useGridViewStore } from './state';

// SQL syntax samples, not wording.
const WHERE_EXAMPLE = "status = 'paid'";
const ORDER_BY_EXAMPLE = 'placed_at DESC';

const props = defineProps<{ tab: DataTabRecord }>();
const connectionsStore = useConnectionsStore();
const gridViewStore = useGridViewStore();

const rt = computed(() => gridViewStore.runtime[props.tab.id]);

// The failure shows in DataView.vue's error strip; this points at the causing field.
const hasError = computed(() => rt.value?.status === 'error');

// Same dialect as PreviewCommandPanel.vue; `undefined` for non-SQL kinds, treated as non-Postgres.
const dialect = computed(() =>
  sqlDialectFor(connectionsStore.connectionRecord(props.tab.connectionId)?.kind),
);
const whereCandidates = computed(() => buildWhereCandidates(props.tab.id, dialect.value));
const orderByCandidates = computed(() => buildOrderByCandidates(props.tab.id, dialect.value));

function sortToText(sort: SortSpec | null): string {
  if (!sort) return '';
  if (sort.kind === 'text') return sort.text;
  return sort.terms
    .map((t) => {
      const column = identNeedsQuoting(dialect.value, t.column)
        ? quoteIdent(dialect.value, t.column)
        : t.column;
      return `${column} ${t.direction.toUpperCase()}`;
    })
    .join(', ');
}

// Draft text lives in the runtime store: tab switches without a blur would drop it.
const whereText = computed({
  get: () => gridViewStore.runtime[props.tab.id]?.whereDraft ?? props.tab.state.filter ?? '',
  set: (v: string) => gridViewStore.setFilterDraft(props.tab.id, { where: v }),
});
const orderByText = computed({
  get: () => gridViewStore.runtime[props.tab.id]?.orderByDraft ?? sortToText(props.tab.state.sort),
  set: (v: string) => gridViewStore.setFilterDraft(props.tab.id, { orderBy: v }),
});

// Watch two primitive getters: `patchDataTabState` mutates `tab.state` in place, so `watch(tab)`
// misses it. External change beats a draft.
watch(
  () => props.tab.state.filter,
  () => gridViewStore.setFilterDraft(props.tab.id, { where: null }),
);
watch(
  () => props.tab.state.sort,
  () => gridViewStore.setFilterDraft(props.tab.id, { orderBy: null }),
);

function recordHistory(where: string | null, orderBy: SortSpec | null): void {
  if (!props.tab.connectionId) return;
  // A no-op filter (both null) is dropped server-side.
  fireAndForget(
    control.queriesHistoryRecord(props.tab.connectionId, props.tab.path, where, orderBy),
    'recordFilterHistory',
  );
}

async function applyWhere(): Promise<void> {
  const value = whereText.value.trim() === '' ? null : whereText.value.trim();
  // Blur fires on every focus loss; re-applying an unchanged WHERE would reset paging and race
  // `runCount`.
  if (value === (props.tab.state.filter ?? null)) {
    gridViewStore.setFilterDraft(props.tab.id, { where: null });
    return;
  }
  await gridViewStore.setFilter(props.tab.id, value);
  gridViewStore.setFilterDraft(props.tab.id, { where: null });
  recordHistory(value, props.tab.state.sort);
}

async function applyOrderBy(): Promise<void> {
  const text = orderByText.value.trim();
  const sort: SortSpec | null = text === '' ? null : { kind: 'text', text };
  await gridViewStore.setSort(props.tab.id, sort);
  gridViewStore.setFilterDraft(props.tab.id, { orderBy: null });
  recordHistory(props.tab.state.filter, sort);
}

// Permanent filter row: Clear empties both fields and refetches via `setFilter`/`setSort`.
async function onClear(): Promise<void> {
  gridViewStore.setFilterDraft(props.tab.id, { where: '', orderBy: '' });
  await gridViewStore.setFilter(props.tab.id, null);
  await gridViewStore.setSort(props.tab.id, null);
  gridViewStore.setFilterDraft(props.tab.id, { where: null, orderBy: null });
  recordHistory(null, null);
}

// AutocompleteField's `@escape` fires only once its dropdown is closed.
function onWhereEscape(): void {
  gridViewStore.setFilterDraft(props.tab.id, { where: null });
  (document.activeElement as HTMLElement | null)?.blur();
}
function onOrderByEscape(): void {
  gridViewStore.setFilterDraft(props.tab.id, { orderBy: null });
  (document.activeElement as HTMLElement | null)?.blur();
}

const historyOpen = ref(false);
// PopoverAnchor's `:reference` takes the trigger's DOM node directly.
const historyTriggerEl = ref<{ $el: HTMLElement } | null>(null);

function applyFromHistory(where: string | null, orderBy: SortSpec | null): void {
  gridViewStore.setFilterDraft(props.tab.id, { where: where ?? '', orderBy: sortToText(orderBy) });
  void gridViewStore
    .setFilter(props.tab.id, where)
    .then(() => gridViewStore.setSort(props.tab.id, orderBy))
    .then(() => gridViewStore.setFilterDraft(props.tab.id, { where: null, orderBy: null }));
}
</script>

<template>
  <!-- Permanent row, so Clear rather than a close button that would change the grid height. -->
  <div class="relative">
    <TooltipIconButton
      :icon="ICON.history"
      :label="t('studio.common.savedAndRecentFilters.label')"
      ref="historyTriggerEl"
      :pressed="historyOpen"
      data-testid="filter-history-button"
      @click="historyOpen = !historyOpen"
    />
    <Popover :open="historyOpen" @update:open="(v) => (historyOpen = v)">
      <PopoverAnchor
        :reference="(historyTriggerEl?.$el as HTMLElement) ?? undefined"
        class="hidden"
      />
      <FilterHistoryMenu
        v-if="historyOpen"
        :connection-id="tab.connectionId"
        :path="tab.path"
        :current-filter="tab.state.filter"
        :current-sort="tab.state.sort"
        @apply="applyFromHistory"
        @close="historyOpen = false"
      />
    </Popover>
  </div>
  <div class="flex-1 min-w-0">
    <AutocompleteField
      :aria-label="t('studio.grid.filter.where.label')"
      v-model="whereText"
      class="w-full"
      prefix="WHERE"
      :prefix-active="!!tab.state.filter"
      :placeholder="WHERE_EXAMPLE"
      data-testid="filter-where-input"
      :invalid="hasError"
      :candidates="whereCandidates"
      language="sql"
      :sql-dialect="dialect"
      @enter="applyWhere"
      @escape="onWhereEscape"
      @blur="applyWhere"
    />
  </div>
  <div class="w-56 shrink-0">
    <AutocompleteField
      :aria-label="t('studio.grid.filter.orderBy.label')"
      v-model="orderByText"
      class="w-full"
      prefix="ORDER BY"
      :prefix-active="!!tab.state.sort"
      :placeholder="ORDER_BY_EXAMPLE"
      data-testid="filter-orderby-input"
      :candidates="orderByCandidates"
      language="sql"
      :sql-dialect="dialect"
      @enter="applyOrderBy"
      @escape="onOrderByEscape"
      @blur="applyOrderBy"
    />
  </div>
  <TextTooltip :text="t('studio.common.clearFilters.tooltip')">
    <Button variant="toolbar" size="kira" @click="onClear"
      ><CodiconIcon :name="ICON.clearAll" :size="13" />{{ t('common.action.clear.label') }}</Button
    >
  </TextTooltip>
</template>
