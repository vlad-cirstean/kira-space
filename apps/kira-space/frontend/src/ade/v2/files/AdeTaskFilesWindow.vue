<script setup lang="ts">
import EmptyState from '@theme/components/EmptyState.vue';
import { t } from '@theme/i18n';
import { ICON } from '@theme/icons';
import { paneFrame, windowBody } from '@theme/lib/frames';
import { computed } from 'vue';
import FilesWindowStatusBar from '../../../workbench/FilesWindowStatusBar.vue';
import { useBoard } from '../queries';
import { useTaskHue } from '../readQueries';
import { useAdeFilesWindowStore } from '../state/adeFilesWindow';
import TaskWindowTitleBar from '../window/TaskWindowTitleBar.vue';
import { useTaskWindowTitle } from '../window/useTaskWindowTitle';
import AdeTaskFiles from './AdeTaskFiles.vue';

const store = useAdeFilesWindowStore();
const board = useBoard();
const taskId = computed(() => store.taskId ?? '');
const { task, title, loading } = useTaskWindowTitle(() => store.taskId);
const hue = useTaskHue(() => store.taskId);
</script>

<template>
  <div class="flex h-full flex-col" data-testid="ade-files-window">
    <TaskWindowTitleBar
      :hue="hue"
      :icon="ICON.taskFiles"
      :kind="t('common.module.files.label')"
      :title="title"
      :loading="loading"
      testid="ade-files-window-header"
      title-testid="ade-files-window-title"
    />
    <div :class="windowBody">
      <section :class="paneFrame" class="min-w-0 flex-1">
        <EmptyState
          v-if="board.data.value && !task"
          fill
          icon="folder"
          :title="t('space.ade.files.window.gone.empty')"
          data-testid="ade-files-window-gone"
        />
        <AdeTaskFiles v-else-if="task" :task-id="taskId" :branch-id="store.branchId ?? ''" />
      </section>
    </div>
    <FilesWindowStatusBar />
  </div>
</template>
