<script setup lang="ts">
import type { CommitStore, FileChangeKind } from '@kira/git-core';
import EmptyState from '@theme/components/EmptyState.vue';
/** Click-through target of the uncommitted-changes strip: `DetailPane.vue`'s sibling for the working tree (no sha,
 *  author, parents), not a mode of it (`CommitMeta.vue` has nothing to show). `store`/`actions` are shared instances;
 *  `FileTree.vue` reads only `copy`/`announce`/`capabilities`, never the commit-shaped
 *  `openInEditor`/`openAllChanges`. */
import { t } from '@theme/i18n';
import ViewToolbar from '@workbench/components/ViewToolbar.vue';
import { computed } from 'vue';
import { openFileAnnounced } from '../lib/openFileAnnounced.ts';
import type { DetailActions } from '../state/detailActions.ts';
import type { WorkingDetailState } from '../state/working.ts';
import FileTree from './FileTree.vue';

const props = defineProps<{
  workingState: WorkingDetailState;
  store: CommitStore;
  actions: DetailActions;
  /** Calls `editor.openWorkingDiff`; a narrow callback, since `DetailActions.openInEditor` is shaped for a commit
   *  sha/parentIndex. */
  openFile: (params: {
    path: string;
    originalPath: string | undefined;
    status: FileChangeKind;
    pinned: boolean;
  }) => Promise<void>;
}>();

const files = computed(() => props.workingState.files.value);

function onOpenFile(index: number, pinned: boolean): void {
  const file = files.value[index];
  if (!file) return;
  openFileAnnounced(props.actions, file.path, () =>
    props.openFile({
      path: file.path,
      originalPath: file.originalPath,
      status: file.kind,
      pinned,
    }),
  );
}
</script>

<template>
  <div class="flex flex-col min-h-0 h-full">
    <ViewToolbar data-testid="detail-head">
      <span class="min-w-0 truncate text-kira-md text-fg">{{ t('git.detail.working.title') }}</span>
    </ViewToolbar>
    <EmptyState
      v-if="workingState.error.value"
      fill
      icon="warning"
      :title="t('common.state.loadFailed.title')"
      :description="t('git.detail.working.error', { error: workingState.error.value })"
    />
    <FileTree
      v-else
      class="flex-auto min-h-0"
      :files="files"
      :selected-file="workingState.selectedFile.value"
      :list-mode="workingState.listMode.value"
      :filter="workingState.filter.value"
      :parents="[]"
      :parent-index="0"
      :store="store"
      :actions="actions"
      @select-file="workingState.selectFile($event)"
      @open-file="onOpenFile"
      @update:list-mode="workingState.setListMode($event)"
      @update:filter="workingState.setFilter($event)"
    />
  </div>
</template>
