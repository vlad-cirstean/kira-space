<script setup lang="ts">
import { hueOfSlot } from '@theme/colour';
import EmptyState from '@theme/components/EmptyState.vue';
import { t } from '@theme/i18n';
import { paneFrame, windowBody } from '@theme/lib/frames';
import ColourBand from '@workbench/components/ColourBand.vue';
import TitleBarBase from '@workbench/components/TitleBar.vue';
import TitleBarTitle from '@workbench/components/TitleBarTitle.vue';
import { computed } from 'vue';
import FilesWindowStatusBar from '../../../workbench/FilesWindowStatusBar.vue';
import { taskTitle } from '../board/labels';
import { useBoard } from '../queries';
import { useAdeFilesWindowStore } from '../state/adeFilesWindow';
import AdeTaskFiles from './AdeTaskFiles.vue';

const store = useAdeFilesWindowStore();
const board = useBoard();
const taskId = computed(() => store.taskId ?? '');
const task = computed(() => board.data.value?.tasks.find((x) => x.id === taskId.value));
const hue = computed(() => (task.value ? hueOfSlot(task.value.color) : null));
const title = computed(() => {
  const tk = task.value;
  if (!tk) return '';
  const first = board.data.value?.branches.find((b) => b.id === tk.branchIds[0]);
  return taskTitle(tk, first, '');
});
</script>

<template>
  <div class="flex h-full flex-col" data-testid="ade-files-window">
    <ColourBand :hue="hue" :data-testid="hue ? 'ade-task-band' : undefined">
      <TitleBarBase class="bg-transparent">
        <div class="flex min-w-0 flex-1 items-center gap-2" data-testid="ade-files-window-header">
          <TitleBarTitle data-testid="ade-files-window-title">{{ title }}</TitleBarTitle>
          <span class="shrink-0 text-kira-sm text-muted-foreground">{{
            t('common.module.files.label')
          }}</span>
        </div>
      </TitleBarBase>
    </ColourBand>
    <div :class="windowBody">
      <section :class="paneFrame" class="min-w-0 flex-1">
        <EmptyState
          v-if="board.data.value && !task"
          fill
          icon="folder"
          :title="t('space.ade.files.window.gone.empty')"
          data-testid="ade-files-window-gone"
        />
        <AdeTaskFiles v-else-if="task" :task-id="taskId" />
      </section>
    </div>
    <FilesWindowStatusBar />
  </div>
</template>
