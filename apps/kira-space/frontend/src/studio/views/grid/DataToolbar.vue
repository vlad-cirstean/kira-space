<script setup lang="ts">
import type { PageSize } from '@shared/domain/tabs';
import { useQuery } from '@tanstack/vue-query';
import SecondaryTabs from '@theme/components/SecondaryTabs.vue';
import StatusDot from '@theme/components/StatusDot.vue';
import TooltipIconButton from '@theme/components/TooltipIconButton.vue';
import { Popover, PopoverAnchor } from '@theme/components/ui/popover';
import { t } from '@theme/i18n';
import ToolbarSeparator from '@workbench/components/ToolbarSeparator.vue';
import { computed, ref, useTemplateRef } from 'vue';
import type { DataTabRecord } from '../../../state/tabDomain';
import { useConnectionsStore } from '../../state/connections';
import { loadMaskRuleCounts, maskRuleCountsQueryKey } from '../../state/maskRules';
import PagerControls from '../shared/page/PagerControls.vue';
import { pageSizeOptions } from '../shared/page/sizes';
import ColumnsMenu from './ColumnsMenu.vue';
import { getPage, pageVersion } from './page';
import { usePendingChangesStore } from './pendingChanges';
import { matchedRows } from './search';
import { rowsForSelection } from './slick/rowValues';
import { useGridViewStore } from './state';

// Takes `tab` as a prop like every view's toolbar, not the nullable global activeDataTab: it only
// renders while its tab is active (DataView.vue's v-else-if chain).
const pendingChangesStore = usePendingChangesStore();
const connectionsStore = useConnectionsStore();
const gridViewStore = useGridViewStore();
const props = defineProps<{ tab: DataTabRecord }>();
const emit = defineEmits<{ revealColumn: [name: string] }>();

// SegmentedControl's generic now covers a numeric union too, so this hand-rolled .p-seg
// (kept only because two leaks.spec.ts assertions read .active, since fixed) can be the primitive.
const PAGE_SIZE_OPTIONS = pageSizeOptions('');
const PAGE_SIZE_ITEMS = PAGE_SIZE_OPTIONS.map((o) => ({
  value: String(o.value),
  label: o.label,
  testid: o.testid,
}));

const rt = computed(() => gridViewStore.runtime[props.tab.id]);
const stale = computed(() => gridViewStore.isStale(props.tab.id));

const caps = computed(() => {
  const connectionId = props.tab.connectionId;
  return connectionId ? (connectionsStore.states[connectionId]?.caps ?? null) : null;
});

// Add is gated on writability alone: a no-PK table rejects per cell (`readOnlyReasonFor`, `assertKeyIsPrimaryKey`).
// Delete stages into pendingChanges with no per-cell rejection, so an unactionable click would be silent.
// `!rt.value?.maskPreview` is the toolbar half of the edit lockout (`canEditTable()` closes the grid's paths).
const isWritable = computed(
  () =>
    !!caps.value?.writable &&
    !connectionsStore.connectionRecord(props.tab.connectionId)?.readOnly &&
    !rt.value?.maskPreview &&
    !stale.value &&
    !pendingChangesStore.isCommitting(props.tab.id),
);

// Rendered only with a masked column: an inert toggle is worse than none. Reactive useQuery over the counts
// `loadMaskRuleCounts` warms, current on every `loadMaskRules` write.
const maskRuleCountsQuery = useQuery({
  queryKey: maskRuleCountsQueryKey,
  queryFn: loadMaskRuleCounts,
});
const hasMaskRules = computed(
  () => (maskRuleCountsQuery.data.value?.[props.tab.connectionId ?? ''] ?? 0) > 0,
);
// Preview on while something is staged would mask the staged text with no way to tell it from stored text; forbid the
// combination.
const hasPendingChanges = computed(() => pendingChangesStore.hasPending(props.tab.id));
const maskPreviewTooltip = computed(() => {
  if (hasPendingChanges.value) return t('studio.grid.maskPreview.pendingFirst.tooltip');
  return t(
    rt.value?.maskPreview
      ? 'studio.grid.maskPreview.off.tooltip'
      : 'studio.grid.maskPreview.on.tooltip',
  );
});
const addRowTooltip = computed(() => {
  if (isWritable.value) return t('studio.grid.addRow.label');
  if (stale.value) return t('studio.common.connectionLost.tooltip');
  return t(
    rt.value?.maskPreview
      ? 'studio.grid.maskedEdit.tooltip'
      : 'studio.common.connectionReadOnly.tooltip',
  );
});
// A failed refresh keeps the old count on screen; a failed first count has none to keep.
const countTooltip = computed(() => {
  const count = rt.value?.count;
  const error = rt.value?.countError;
  if (!count) {
    return error
      ? t('studio.common.countFailed.tooltip', { error })
      : t('studio.grid.count.tooltip');
  }
  const total = t(
    count.exact ? 'studio.grid.count.exact.tooltip' : 'studio.grid.count.approx.tooltip',
    { count: count.value },
  );
  return [
    total,
    count.stale ? t('studio.grid.count.stale.tooltip') : null,
    error ? t('studio.grid.count.refreshFailed.tooltip', { error }) : null,
  ]
    .filter(Boolean)
    .join('. ');
});
function onToggleMaskPreview(): void {
  if (hasPendingChanges.value) return;
  gridViewStore.toggleMaskPreview(props.tab.id);
}

// The row delete gate. ClickHouse is writable but has no addressable row (MergeTree PRIMARY KEY is a sparse index),
// so `isWritable` is not enough; also needs a selection (`onDeleteRow` returns without one) and a primary key
// (`stageDelete` cannot resolve without). `runtime` is a reactive() map: no version read, unlike `hasPrimaryKey`
// (plain Map, `pageVersion.n`).
const hasSelection = computed(() => !!gridViewStore.runtime[props.tab.id]?.selection);
const hasPrimaryKey = computed(() => {
  void pageVersion.n;
  return getPage(props.tab.id)?.columns.some((c) => c.isPrimaryKey) ?? false;
});
const canDeleteRows = computed(
  () => isWritable.value && !!caps.value?.canDelete && hasPrimaryKey.value && hasSelection.value,
);
// A disabled control names the actual condition, most fundamental first: read-only connection or engine that cannot
// delete, missing primary key, empty selection.
const deleteRowTooltip = computed(() => {
  if (canDeleteRows.value) return t('studio.grid.deleteRows.aria');
  if (stale.value) return t('studio.common.connectionLost.tooltip');
  if (rt.value?.maskPreview) return t('studio.grid.maskedEdit.tooltip');
  if (!isWritable.value) return t('studio.common.connectionReadOnly.tooltip');
  if (!caps.value?.canDelete) return t('studio.grid.deleteUnsupported.tooltip');
  if (!hasPrimaryKey.value) return t('studio.grid.noPrimaryKey.tooltip');
  return t('studio.grid.selectRowsFirst.tooltip');
});

function onFirst(): void {
  void gridViewStore.goFirst(props.tab.id);
}
function onPrev(): void {
  void gridViewStore.goPrev(props.tab.id);
}
function onNext(): void {
  void gridViewStore.goNext(props.tab.id);
}
function onLast(): void {
  void gridViewStore.goLast(props.tab.id);
}
function onJump(pageIndex: number): void {
  void gridViewStore.goToPage(props.tab.id, pageIndex);
}
function onCount(): void {
  void gridViewStore.runCount(props.tab.id);
}
function onPageSize(size: PageSize): void {
  void gridViewStore.setPageSize(props.tab.id, size);
}
function onToggleSearch(): void {
  gridViewStore.toggleSearchOpen(props.tab.id);
}

const columnsOpen = ref(false);
const columnsMenu = useTemplateRef<{ focusSearch: () => void }>('columnsMenu');
// Opening focuses the search box through the menu's own open-auto-focus; an open menu is focused here.
function openColumnSearch(): void {
  if (columnsOpen.value) columnsMenu.value?.focusSearch();
  else columnsOpen.value = true;
}
defineExpose({ openColumnSearch });
const columnsAnchorRef = ref<HTMLElement | null>(null);

// Count Badge on the Columns button, "selected / total": display-only derivation from data already read.
const columnCount = computed(() => {
  const total = rt.value?.meta?.columns.length;
  if (!total) return null;
  const projection = props.tab.state.projection;
  return { shown: projection ? projection.length : total, total };
});

// Corner mark when the column set deviates from default (hidden columns or dragged order): a plain dot ("5 / 5" says
// nothing, and does not fit 22px); exact numbers in the tooltip.
const columnsIndicator = computed(() => {
  const state = props.tab.state;
  return state.projection !== null || state.columnOrder !== null;
});

function onAddRow(): void {
  const p = getPage(props.tab.id);
  if (!p) return;
  // A generated column is never seeded — the server computes it, and an explicit NULL
  // for it would make the insert fail outright on an engine that enforces this.
  pendingChangesStore.addInsertRow(
    props.tab.id,
    p.columns.filter((c) => !c.generated).map((c) => c.name),
  );
}

// A selection at or past the real row count addresses an appended pending-insert row: deleting discards it rather
// than staging a delete that can never resolve. Routed through `rowsForSelection` like every act-on-selection site.
function onDeleteRow(): void {
  const r = gridViewStore.runtime[props.tab.id];
  const sel = r?.selection;
  if (!sel) return;
  const p = getPage(props.tab.id);
  const rowCount = p?.rowCount ?? 0;
  const rows = rowsForSelection(sel, matchedRows(props.tab.id), rowCount);

  const realRows = rows.filter((row) => row < rowCount);
  if (realRows.length) pendingChangesStore.stageDelete(props.tab.id, realRows);

  const inserts = pendingChangesStore.pendingFor(props.tab.id)?.inserts ?? [];
  for (const row of rows.filter((row) => row >= rowCount)) {
    const insert = inserts[row - rowCount];
    if (insert) pendingChangesStore.discardInsertRow(props.tab.id, insert.id);
  }
}
</script>

<template>
  <!-- ViewChrome's Refresh/Stop group renders ahead of this slot, so the leading sep matches other views' #toolbar. -->
  <ToolbarSeparator />

  <!-- Navigation sits beside the page-size picker it pages through. A jump-to-page input, not "row 1-200 of N":
       cursor/offset paging has no such readout until the count query has run. Not applied to DocumentView.vue. -->
  <PagerControls
    :page-index="tab.state.pageIndex"
    :page-size="tab.state.pageSize"
    :count="rt?.count?.value ?? null"
    :has-more="!!rt?.hasMore"
    testid-prefix=""
    :last-tooltip="t('studio.grid.pager.countFirst.tooltip')"
    :strategy="rt?.lastStrategy"
    @first="onFirst"
    @prev="onPrev"
    @next="onNext"
    @last="onLast"
    @jump="onJump"
  />

  <SecondaryTabs
    variant="segmented"
    :model-value="String(tab.state.pageSize)"
    :items="PAGE_SIZE_ITEMS"
    data-testid="page-size-picker"
    @update:model-value="(v) => onPageSize(Number(v) as PageSize)"
  />

  <ToolbarSeparator />

  <div class="flex items-center gap-1.5 min-w-0">
    <!-- `setFilter` nulls `count` before a fresh count runs, so a failure right after has none to show; a failed
         refresh of an existing count keeps it on screen with the error appended. -->
    <TooltipIconButton
      icon="symbol-number"
      :label="countTooltip"
      :aria-label="t('studio.grid.count.tooltip')"
      content-testid="toolbar-count-tooltip"
      data-testid="toolbar-count"
      :tone="rt?.countError ? 'error' : rt?.count?.stale ? 'warn' : undefined"
      @click="onCount"
    />

    <Popover :open="columnsOpen" @update:open="columnsOpen = $event">
      <div ref="columnsAnchorRef" class="relative">
        <TooltipIconButton
          icon="list-selection"
          :label="
            columnCount
              ? t('studio.grid.columns.shown.tooltip', columnCount)
              : t('studio.common.columns.label')
          "
          :aria-label="t('studio.common.columns.label')"
          shortcut="data.filterColumns"
          class="relative"
          data-testid="toolbar-columns"
          :aria-expanded="columnsOpen"
          @click="columnsOpen = !columnsOpen"
        >
          <template #badge>
            <StatusDot v-if="columnsIndicator" tone="state-on" class="absolute top-0.5 right-0.5" />
          </template>
        </TooltipIconButton>
        <PopoverAnchor :reference="columnsAnchorRef ?? undefined" />
      </div>
      <ColumnsMenu
        v-if="columnsOpen"
        ref="columnsMenu"
        :tab-id="tab.id"
        :caps="caps"
        @reveal-column="emit('revealColumn', $event)"
      />
    </Popover>
  </div>

  <ToolbarSeparator />

  <div class="flex items-center gap-1.5 min-w-0">
    <TooltipIconButton
      icon="add"
      :label="addRowTooltip"
      :aria-label="t('studio.grid.addRow.label')"
      disabled-trigger
      data-testid="toolbar-add-row"
      :disabled="!isWritable"
      @click="onAddRow"
    />
    <TooltipIconButton
      icon="trash"
      :label="deleteRowTooltip"
      :aria-label="t('studio.grid.deleteRows.aria')"
      disabled-trigger
      shortcut="grid.deleteRows"
      data-testid="toolbar-delete-row"
      :disabled="!canDeleteRows"
      @click="onDeleteRow"
    />
    <TooltipIconButton
      icon="search"
      :label="t('studio.common.searchPage.label')"
      :pressed="!!rt?.searchOpen"
      shortcut="view.find"
      data-testid="toolbar-search"
      @click="onToggleSearch"
    />
    <TooltipIconButton
      v-if="hasMaskRules"
      icon="eye-closed"
      :label="maskPreviewTooltip"
      :aria-label="t('studio.grid.maskPreview.aria')"
      disabled-trigger
      :pressed="!!rt?.maskPreview"
      :disabled="hasPendingChanges"
      data-testid="toolbar-mask-preview"
      @click="onToggleMaskPreview"
    />
  </div>
</template>
