<script setup lang="ts">
import { pathTail } from '@shared/domain/tree';
import { inkTextClass } from '@theme/colour';
import EmptyState from '@theme/components/EmptyState.vue';
import TooltipIconButton from '@theme/components/TooltipIconButton.vue';
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { Badge } from '@theme/components/ui/badge';
import { Button } from '@theme/components/ui/button';
import { Popover, PopoverAnchor } from '@theme/components/ui/popover';
import { t } from '@theme/i18n';
import { ICON } from '@theme/icons';
import RunState from '@theme/RunState.vue';
import { errorText } from '@workbench/bridge/codedError';
import ViewHead from '@workbench/components/ViewHead.vue';
import ViewToolbar from '@workbench/components/ViewToolbar.vue';
import { registerCommand } from '@workbench/shortcuts/commands';
import { useShortcut } from '@workbench/shortcuts/useShortcut';
import { useConfirmDialogStore } from '@workbench/state/confirmDialog';
import { computed, onMounted, onUnmounted, ref, useTemplateRef } from 'vue';
import type { DataTabRecord } from '../../../state/tabDomain';
import { confirmOverwrite } from '../../state/confirmOverwrite';
import { useConnectionsStore } from '../../state/connections';
import { nodeKindLabel } from '../../state/nodeKindLabel';
import { useRunState } from '../../state/runState';
import EngineIcon from '../../theme/EngineIcon.vue';
import CellEditorDock from '../shared/celleditor/CellEditorDock.vue';
import SearchToolbar from '../shared/page/SearchToolbar.vue';
import StaleDataStrip from '../shared/StaleDataStrip.vue';
import { ancestorPathPrefix } from '../shared/targetPath';
import { refreshOrReconnect, useConnectionGate } from '../shared/useConnectionGate';
import DataToolbar from './DataToolbar.vue';
import FilterToolbar from './FilterToolbar.vue';
import { flushOpenEdit } from './openEdit';
import PreviewCommandPanel from './PreviewCommandPanel.vue';
import { getPage, pageVersion } from './page';
import { usePendingChangesStore } from './pendingChanges';
import SlickGridHost from './SlickGridHost.vue';
import { type Match, pageSearchApi } from './search';
import { useGridViewStore } from './state';

// MainView.vue keys this by tab.id (one instance per tab), so onMounted fires fresh per tab switch: per-tab
// load-on-activate and scroll restore work without a watcher.
const pendingChangesStore = usePendingChangesStore();
const connectionsStore = useConnectionsStore();
const gridViewStore = useGridViewStore();
const props = defineProps<{ tab: DataTabRecord }>();

const { needsReconnect, reconnecting, onReconnectAndLoad } = useConnectionGate(
  () => props.tab,
  () => gridViewStore.load(props.tab.id),
);

const rt = computed(() => gridViewStore.runtime[props.tab.id]);

// Shown page outlived its connection: kept, read-only, behind StaleDataStrip.
const stale = computed(() => gridViewStore.isStale(props.tab.id));
const hasPage = computed(() => {
  void pageVersion.n;
  return !!getPage(props.tab.id);
});

const connRecord = computed(() => connectionsStore.connectionRecord(props.tab.connectionId));

const iconClass = computed(() => inkTextClass(connRecord.value?.color));

// ViewChrome/ViewHeader/RunState inlined at this call site (no library counterpart).
const railColor = computed(() => (connRecord.value ? (connRecord.value.color ?? null) : undefined));
const runState = useRunState(() => props.tab.id);

const targetTail = computed(() => pathTail(props.tab.path));

const KIND_ICON: Record<string, string> = {
  table: 'table',
  view: 'eye',
  matview: 'symbol-structure',
};
const targetIcon = computed(() => {
  const kind = targetTail.value?.kind;
  return (kind && KIND_ICON[kind]) || 'table';
});

// Shared with DocumentView.vue's own identical breadcrumb prefix.
const pathPrefix = computed(() => ancestorPathPrefix(props.tab.connectionId, props.tab.path));

// Header facts: kind, column count and read-only state are known on open; the row count appears only once the user
// has pressed Σ (automatic counting is forbidden).
const columnCount = computed(() => rt.value?.meta?.columns.length ?? null);
const isWritable = computed(() => !!caps.value?.writable && !connRecord.value?.readOnly);
// Masked reads as read-only (preview cannot be on while anything is pending, so the badge needs no finer
// distinction).
const effectivelyWritable = computed(
  () => isWritable.value && !rt.value?.maskPreview && !stale.value,
);
const primaryKeyLabel = computed(() => {
  const names = rt.value?.meta?.columns.filter((c) => c.isPrimaryKey).map((c) => c.name) ?? [];
  return names.length ? t('studio.grid.primaryKey.status', { names: names.join(', ') }) : null;
});

// Pending-changes group lives here to land in ViewChrome's #toolbar-end slot: a component inside #toolbar cannot
// render into a sibling named slot.
const caps = computed(() => {
  const connectionId = props.tab.connectionId;
  return connectionId ? (connectionsStore.states[connectionId]?.caps ?? null) : null;
});
const tabHasPending = computed(() => pendingChangesStore.hasPending(props.tab.id));
const pendingCount = computed(() => {
  const p = pendingChangesStore.pendingFor(props.tab.id);
  if (!p) return 0;
  return p.edits.size + p.deletes.size + p.inserts.length;
});
const offPageCount = computed(() => pendingChangesStore.offPageCount(props.tab.id));
const committing = computed(() => pendingChangesStore.isCommitting(props.tab.id));
const previewOpen = ref(false);
const previewAnchorRef = ref<HTMLElement | null>(null);

// `commitPending` rejections (constraint violation, type error, read-only refusal) need a try/catch and a message;
// the staged set survives failure (`clearPending` runs on success only). Cancel keeps staged rows; only the explicit
// button drops them.
function confirmKeepUnmatched(count: number): Promise<boolean> {
  return useConfirmDialogStore()
    .confirm({
      title: t('studio.grid.commitUnknown.title'),
      message: t('studio.grid.commitUnknown.body', { count }),
      confirmLabel: t('studio.grid.commitUnknown.confirm'),
      tone: 'danger',
    })
    .then((discard) => !discard);
}

async function onCommit(): Promise<void> {
  if (!props.tab.connectionId || stale.value) return;
  // An open inline edit stages here, before the plan is built and the store starts refusing edits.
  flushOpenEdit(props.tab.id);
  try {
    await pendingChangesStore.commitPending(
      props.tab.connectionId,
      props.tab.path,
      props.tab.id,
      async () => {
        gridViewStore.setActionError(props.tab.id, null);
        await gridViewStore.reloadAfterMutation(props.tab.id);
      },
      confirmOverwrite,
      {
        reload: () => gridViewStore.reloadAfterMutation(props.tab.id, { strict: true }),
        confirmKeep: confirmKeepUnmatched,
      },
    );
  } catch (err) {
    gridViewStore.setActionError(props.tab.id, errorText(err));
  }
}

function onDiscard(): void {
  pendingChangesStore.discardPending(props.tab.id);
  // P43 F5/D7: a discard resolves the very staging that a prior actionError was about — an error
  // strip surviving it would be pointing at a change that no longer exists.
  gridViewStore.setActionError(props.tab.id, null);
}

function onRefresh(): void {
  refreshOrReconnect(needsReconnect.value, onReconnectAndLoad, () =>
    gridViewStore.reload(props.tab.id),
  );
}
function onStop(): void {
  gridViewStore.stop(props.tab.id);
}

const rootEl = useTemplateRef<HTMLElement>('rootEl');
useShortcut(rootEl, ['data.filterColumns'], () => dataToolbarRef.value?.openColumnSearch(), {
  capture: true,
});

let unregisterCommands: Array<() => void> = [];

onMounted(() => {
  if (!needsReconnect.value && !gridViewStore.runtime[props.tab.id]) {
    void gridViewStore.load(props.tab.id);
  }
  // Mounted only while its tab is active (MainView.vue's `v-else-if`), so registering here makes Find/Refresh act on
  // the visible data tab.
  unregisterCommands = [
    registerCommand('view.find', () => gridViewStore.toggleSearchOpen(props.tab.id)),
    // The shortcut/palette path needs the reconnect-or-refresh semantics of the visible button; a bare reload() is a
    // no-op behind the reconnect gate.
    registerCommand('view.refresh', () => onRefresh()),
  ];
});

onUnmounted(() => {
  for (const off of unregisterCommands) off();
});

const dataGridRef = ref<{
  revealPageCell: (row: number, pageCol: number) => boolean;
  revealColumn: (name: string) => boolean;
} | null>(null);
const dataToolbarRef = ref<{ openColumnSearch: () => void } | null>(null);

// `match.col` is a page column index.
function onGoToMatch(match: Match): void {
  dataGridRef.value?.revealPageCell(match.row, match.col);
}
function onRevealColumn(name: string): void {
  dataGridRef.value?.revealColumn(name);
}
function onCloseSearch(): void {
  gridViewStore.setSearchOpen(props.tab.id, false);
}
</script>

<template>
  <div ref="rootEl" class="h-full flex flex-col min-h-0">
    <ViewHead
      testid="view-head"
      :color="railColor"
      :icon="targetIcon"
      :icon-class="iconClass"
      :prefix="pathPrefix || undefined"
      :title="targetTail?.name ?? tab.path"
      title-testid="grid-target"
    >
      <template v-if="connRecord?.kind" #lead
        ><EngineIcon :kind="connRecord.kind" :size="13" /></template
      >
      <Badge v-if="targetTail?.kind" data-testid="grid-kind-badge">{{
        nodeKindLabel(targetTail.kind)
      }}</Badge>
      <Badge v-if="columnCount !== null" data-testid="grid-column-count-badge">{{
        t('studio.grid.columnCount.status', { count: columnCount })
      }}</Badge>
      <Badge data-testid="grid-writable-badge">{{
        effectivelyWritable ? t('studio.grid.writable.status') : t('common.state.readOnly.status')
      }}</Badge>
      <Badge v-if="rt?.count" data-testid="grid-row-count-badge">{{
        t('studio.grid.rowCount.status', { count: rt.count.value })
      }}</Badge>
      <template #actions>
        <Badge data v-if="primaryKeyLabel" variant="info" data-testid="grid-pk-chip">{{
          primaryKeyLabel
        }}</Badge>
      </template>
    </ViewHead>
    <ViewToolbar data-testid="data-toolbar">
      <div class="flex items-center gap-1.5 min-w-0">
        <TooltipIconButton
          :icon="ICON.refresh"
          :label="t('common.action.refresh.label')"
          disabled-trigger
          shortcut="view.refresh"
          data-testid="toolbar-refresh"
          :disabled="!!rt?.opId"
          @click="onRefresh"
        />
        <TooltipIconButton
          :icon="ICON.stop"
          :label="t('common.action.stop.label')"
          disabled-trigger
          :tone="rt?.opId ? 'error' : undefined"
          data-testid="toolbar-stop"
          :disabled="!rt?.opId"
          @click="onStop"
        />
      </div>
      <DataToolbar ref="dataToolbarRef" :tab="tab" @reveal-column="onRevealColumn" />
      <span class="ml-auto" />
      <RunState :state="runState" />
      <!-- Pending edits as a count with both actions; Commit is the only accent-filled control on screen. The
           preview-command eye sits in this group. -->
      <div class="flex items-center gap-1.5 min-w-0">
        <template v-if="tabHasPending">
          <Badge variant="warn" data-testid="pending-count-chip">{{
            t('studio.grid.pending.rows.status', { count: pendingCount })
          }}</Badge>
          <span
            v-if="offPageCount > 0"
            class="text-kira-sm text-muted-foreground truncate"
            data-testid="pending-off-page"
            >{{
              t('studio.grid.pending.offPage.status', { count: offPageCount })
            }}</span
          >
          <Popover :open="previewOpen" @update:open="previewOpen = $event">
            <div ref="previewAnchorRef" class="relative">
              <TooltipIconButton
                icon="eye"
                :label="
                  stale
                    ? t('studio.common.connectionLost.tooltip')
                    : isWritable
                      ? t('studio.grid.previewCommand.label')
                      : t('studio.common.connectionReadOnly.tooltip')
                "
                :aria-label="t('studio.grid.previewCommand.label')"
                disabled-trigger
                data-testid="toolbar-preview-command"
                :disabled="!isWritable || committing || stale"
                @click="previewOpen = !previewOpen"
              />
              <PopoverAnchor :reference="previewAnchorRef ?? undefined" />
            </div>
            <PreviewCommandPanel v-if="previewOpen" :tab-id="tab.id" @close="previewOpen = false" />
          </Popover>
          <TooltipIconButton
            :icon="ICON.reset"
            :label="t('studio.grid.discardPending.label')"
            disabled-trigger
            data-testid="toolbar-discard-changes"
            :disabled="committing || (!isWritable && !stale)"
            @click="onDiscard"
          />
          <TooltipIconButton
            icon="save"
            :label="
              stale
                ? t('studio.common.connectionLost.tooltip')
                : t('studio.grid.commitPending.label')
            "
            :aria-label="t('studio.grid.commitPending.label')"
            disabled-trigger
            variant="dialog-primary"
            data-testid="toolbar-commit-changes"
            :disabled="!isWritable || committing || stale"
            @click="onCommit"
          />
        </template>
      </div>
    </ViewToolbar>
    <ViewToolbar data-testid="filter-toolbar">
      <FilterToolbar :tab="tab" />
    </ViewToolbar>

    <!-- Below the filter row, not floating over the grid: a bottom dock overlapped the last visible row and read as
         a bug. -->
    <SearchToolbar
      v-if="rt?.searchOpen"
      :tab-id="tab.id"
      :is-open="() => !!gridViewStore.runtime[tab.id]?.searchOpen"
      testid-prefix=""
      kind="rows"
      :api="pageSearchApi"
      :mask-preview-on="!!rt?.maskPreview"
      @go-to-match="onGoToMatch"
      @close="onCloseSearch"
    />

    <div class="flex flex-1 min-h-0 flex-col">
      <div class="flex min-h-0 flex-1 flex-col">
        <EmptyState
          v-if="needsReconnect && !hasPage"
          data-testid="reconnect-panel"
          icon="plug"
          :title="t('studio.common.disconnected.empty')"
        >
          <Button
            variant="dialog-primary"
            size="kira-lg"
            data-testid="reconnect-load"
            :pending="reconnecting"
            @click="onReconnectAndLoad"
          >
            {{ t('studio.common.reconnectAndLoad.label') }}
          </Button>
        </EmptyState>
        <template v-else>
          <StaleDataStrip
            v-if="stale"
            testid="grid-stale"
            :reconnecting="reconnecting"
            @reconnect="onReconnectAndLoad"
          />
          <!-- Work in progress is the ring + elapsed time beside the starting button (RunState); never a top bar,
               never a spinner replacing the previous page. -->
          <Alert
            strip
            v-if="rt?.status === 'error' && rt.error"
            variant="error"
            data-testid="error-strip"
            class="whitespace-pre-wrap font-data"
          >
            <AlertDescription>{{ rt.error.message }}</AlertDescription>
          </Alert>
          <!-- P43 F5/D7: a failed commit, distinct from a failed load above — the grid is still
               showing a perfectly valid page, only the write was refused. -->
          <Alert
            strip
            v-if="rt?.actionError"
            variant="error"
            data-testid="data-action-error"
            class="whitespace-pre-wrap font-data"
          >
            <AlertDescription>{{ rt.actionError }}</AlertDescription>
          </Alert>
          <!-- The one prose statement that the screen is not the stored data (a preview convenience, not the
               security boundary): a screenshot must not mistake a bucket string for a literal. -->
          <Alert
            strip
            v-if="rt?.maskPreview"
            variant="info"
            icon="eye-closed"
            data-testid="mask-preview-strip"
          >
            <AlertDescription>{{ t('studio.grid.maskPreview.description') }}</AlertDescription>
          </Alert>
          <div class="flex-1 min-h-0 relative">
            <SlickGridHost ref="dataGridRef" :tab-id="tab.id" />
          </div>
        </template>
      </div>
      <CellEditorDock :tab-id="tab.id" />
    </div>
  </div>
</template>
