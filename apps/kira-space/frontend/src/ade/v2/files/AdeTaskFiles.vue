<script setup lang="ts">
import { useQueryClient } from '@tanstack/vue-query';
import EmptyState from '@theme/components/EmptyState.vue';
import SearchField from '@theme/components/SearchField.vue';
import SecondaryTabs from '@theme/components/SecondaryTabs.vue';
import TextTooltip from '@theme/components/TextTooltip.vue';
import TooltipIconButton from '@theme/components/TooltipIconButton.vue';
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { Badge } from '@theme/components/ui/badge';
import { NativeSelect } from '@theme/components/ui/native-select';
import { ResizeHandle } from '@theme/components/ui/resizable';
import { useLiveSize } from '@theme/components/ui/resizable/useLiveSize';
import { t } from '@theme/i18n';
import { useElementSize } from '@vueuse/core';
import { usePersistedState } from '@workbench/behaviour/persisted';
import { errorText } from '@workbench/bridge/codedError';
import { fireAndForget } from '@workbench/bridge/fireAndForget';
import PanelBar from '@workbench/components/PanelBar.vue';
import { useConfirmDialogStore } from '@workbench/state/confirmDialog';
import { computed, onUnmounted, ref, useTemplateRef, watch } from 'vue';
import { control } from '../../../bridge/control';
import HostNotice from '../../../hosts/HostNotice.vue';
import { useFileEditStore } from '../../../state/fileEdit';
import { requestReveal } from '../../../views/repo/reveal';
import { useTaskHostId } from '../readQueries';
import AdeFileSearch from './AdeFileSearch.vue';
import AdeFileTree from './AdeFileTree.vue';
import AdeFileViewer from './AdeFileViewer.vue';
import { useAdeFileSearchStore } from './state/fileSearch';
import { type FilesMode, useAdeFilesUiStore } from './state/filesUi';
import { taskFileTabId, useTaskDir, useTaskFileLaunch } from './useTaskFiles';
import { useTaskFileTargets } from './useTaskFileTargets';

// One branch at a time. The viewer edits the worktree (read only for a host task); leaving a
// file with unsaved edits asks first.
const props = defineProps<{ taskId: string }>();
const filesUi = useAdeFilesUiStore();
const searchStore = useAdeFileSearchStore();
const queryClient = useQueryClient();

const { targets } = useTaskFileTargets(() => props.taskId);
const hostId = useTaskHostId(() => props.taskId);
const view = computed(() => filesUi.view);
const branchId = computed(
  () =>
    targets.value.find((x) => x.branchId === view.value.branchId)?.branchId ??
    targets.value[0]?.branchId ??
    '',
);
const target = computed(() => targets.value.find((x) => x.branchId === branchId.value));
const branchOptions = computed(() =>
  targets.value.map((x) => ({
    value: x.branchId,
    label: x.main
      ? t('space.ade.files.target.main.label', { repo: x.repo })
      : `${x.repo} · ${x.branch}`,
  })),
);

const mode = computed({
  get: () => view.value.mode,
  set: (v: FilesMode) => filesUi.patch({ mode: v }),
});
const filter = computed({
  get: () => view.value.filter,
  set: (v: string) => filesUi.patch({ filter: v }),
});
const modeItems = computed(() => [
  { value: 'files', label: t('common.module.files.label'), testid: 'ade-files-mode-files' },
  { value: 'search', label: t('common.action.search.label'), testid: 'ade-files-mode-search' },
]);
const openFile = computed(() => filesUi.openFile[branchId.value] ?? null);

const listing = useTaskDir(branchId, '');
const truncated = ref(false);
const launch = useTaskFileLaunch(branchId);
// Reveal and Open in VS Code act on the open file, else the worktree root.
const actionPath = computed(() => openFile.value ?? '');
const launchError = computed(() => filesUi.launchError[branchId.value] ?? '');
const listingError = computed(() => (listing.error.value ? errorText(listing.error.value) : ''));

function refresh(): void {
  void queryClient.invalidateQueries({ queryKey: ['adetask', 'files', branchId.value] });
}

const fileEdit = useFileEditStore();
const confirmDialog = useConfirmDialogStore();

// Opening another file or branch drops the open file's draft: ask first, Cancel changes nothing.
async function confirmLeave(): Promise<boolean> {
  const path = openFile.value;
  if (!path || !fileEdit.isDirty(taskFileTabId(branchId.value, path))) return true;
  return confirmDialog.confirm({
    title: t('common.tab.discard.title'),
    message: t('space.ade.files.discard.body', { path }),
    confirmLabel: t('common.action.discard.label'),
    tone: 'danger',
  });
}

async function onOpen(path: string): Promise<void> {
  if (path !== openFile.value && !(await confirmLeave())) return;
  filesUi.openFile[branchId.value] = path;
}
async function onSearchOpen(
  path: string,
  reveal: { line: number; column: number; endColumn?: number },
): Promise<void> {
  if (path !== openFile.value && !(await confirmLeave())) return;
  filesUi.openFile[branchId.value] = path;
  requestReveal(taskFileTabId(branchId.value, path), reveal);
}
// Remounts the select on Cancel: it keeps the choice the user made, though the branch stayed.
const selectKey = ref(0);
async function onBranch(next: string): Promise<void> {
  if (next === branchId.value) return;
  if (await confirmLeave()) filesUi.patch({ branchId: next });
  else selectKey.value++;
}

// The worktree session lives while the window shows it; leaving the branch or closing releases it;
// a native close releases it in Go.
function release(id: string): void {
  if (id === '') return;
  searchStore.cancelSearch(id);
  searchStore.dropSearch(id);
  fireAndForget(control.adeTaskFilesClose(id), 'files');
}
watch(branchId, (_next, prev) => {
  if (prev !== undefined) release(prev);
});
onUnmounted(() => release(branchId.value));

const MIN_PANE = 140;
const MIN_VIEWER = 160;
const body = useTemplateRef<HTMLElement>('body');
const { width: bodyWidth } = useElementSize(body);
const maxPane = computed(() => Math.max(MIN_PANE, bodyWidth.value - MIN_VIEWER));
const storedPane = usePersistedState('kira.ade.files.paneWidth', 220);
const pane = useLiveSize(
  () => Math.max(MIN_PANE, Math.min(maxPane.value, storedPane.value)),
  (w) => {
    storedPane.value = Math.round(w);
  },
);
</script>

<template>
  <EmptyState
    v-if="branchId === ''"
    fill
    icon="folder"
    :title="t('space.ade.files.noRepo.empty')"
    data-testid="ade-files-empty"
  />
  <div v-else class="flex h-full min-h-0 flex-col" data-testid="ade-files-body">
    <HostNotice kind="pane" :host-id="hostId" />
    <PanelBar class="flex-row flex-wrap items-center">
      <NativeSelect
        v-if="targets.length > 1"
        :key="selectKey"
        :aria-label="t('common.field.branch.label')"
        variant="bordered"
        :model-value="branchId"
        data-testid="ade-files-branch"
        @update:model-value="(v) => onBranch(String(v))"
      >
        <option v-for="o in branchOptions" :key="o.value" :value="o.value">{{ o.label }}</option>
      </NativeSelect>
      <TextTooltip v-if="target?.main" :text="t('space.ade.files.main.tooltip')">
        <Badge variant="default" class="shrink-0" data-testid="ade-files-main">{{
          t('common.mainWorktree.tooltip')
        }}</Badge>
      </TextTooltip>
      <SecondaryTabs
        variant="segmented"
        :model-value="mode"
        :items="modeItems"
        data-testid="ade-files-mode"
        @update:model-value="(v) => (mode = v as FilesMode)"
      />
      <div v-if="mode === 'files'" class="min-w-24 flex-1">
        <SearchField
          v-model="filter"
          :placeholder="t('git.fileTree.filter.placeholder')"
          data-testid="ade-files-filter"
        />
      </div>
      <div v-else class="flex-1" />
      <TooltipIconButton
        v-if="launch.canReveal.value"
        icon="folder-opened"
        :text="launch.revealLabel()"
        :label="launch.revealTooltip(actionPath)"
        data-testid="ade-files-reveal"
        @click="launch.reveal(actionPath)"
      />
      <TooltipIconButton
        v-if="launch.canOpenEditor.value"
        icon="code"
        :text="t('space.ade.files.openInEditor.label')"
        :label="launch.editorTooltip(actionPath)"
        data-testid="ade-files-open-editor"
        @click="launch.openInEditor(actionPath)"
      />
      <TooltipIconButton
        icon="refresh"
        :label="t('space.ade.files.refresh.tooltip')"
        data-testid="ade-files-refresh"
        @click="refresh"
      />
    </PanelBar>
    <Alert v-if="launchError" variant="error" data-testid="ade-files-launch-error"
      ><AlertDescription>{{ launchError }}</AlertDescription></Alert
    >
    <Alert v-if="listingError" variant="error" data-testid="ade-files-error"
      ><AlertDescription>{{ listingError }}</AlertDescription></Alert
    >
    <Alert v-else-if="truncated" variant="info" data-testid="ade-files-truncated"
      ><AlertDescription>{{ t('space.ade.files.truncated.hint') }}</AlertDescription></Alert
    >
    <div ref="body" class="flex min-h-0 flex-1">
      <div class="min-h-0 shrink-0" :style="{ width: `${pane.size.value}px` }">
        <AdeFileTree
          v-if="mode === 'files'"
          :branch-id="branchId"
          :worktree="listing.data.value?.root || target?.worktree || ''"
          :filter="filter"
          @open="onOpen"
          @truncated="(v) => (truncated = v)"
        />
        <AdeFileSearch
          v-else
          :branch-id="branchId"
          :worktree="listing.data.value?.root || target?.worktree || ''"
          @open="onSearchOpen"
        />
      </div>
      <ResizeHandle
        line
        :label="t('space.ade.files.resize.label')"
        data-testid="ade-files-resize-handle"
        :min="MIN_PANE"
        :max="maxPane"
        v-bind="pane.bind"
      />
      <div class="min-h-0 min-w-0 flex-1">
        <AdeFileViewer
          v-if="openFile"
          :key="`${branchId}:${openFile}`"
          :branch-id="branchId"
          :path="openFile"
          :host-task="!!hostId"
        />
        <EmptyState
          v-else
          fill
          icon="file"
          :title="t('space.ade.files.viewer.empty')"
          data-testid="ade-files-viewer-empty"
        />
      </div>
    </div>
  </div>
</template>
