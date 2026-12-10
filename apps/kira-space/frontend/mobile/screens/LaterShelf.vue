<script setup lang="ts">
import AdeChip from '@ade/AdeChip.vue';
import { statusOf } from '@ade/board/status';
import { useHostLabels } from '@ade/hostLabels';
import type { Shelf, Task, TaskStatusDef } from '@ade/wire';
import CodiconIcon from '@theme/CodiconIcon.vue';
import SectionHeading from '@theme/components/SectionHeading.vue';
import { t } from '@theme/i18n';
import { moveId, useSortableReorder } from '@workbench/behaviour/sortableReorder';
import RelativeTime from '@workbench/components/RelativeTime.vue';
import { computed, useTemplateRef } from 'vue';
import { newIntentKey, useAdeWrites } from '../state/useAdeWrites';

// Both shelves share a Sortable group, so a row can drop on the other.
const props = defineProps<{
  shelf: Shelf;
  tasks: readonly Task[];
  statuses: readonly TaskStatusDef[];
  defaultStatus: string;
  canWrite: boolean;
}>();
// The parent runs the write on its error surface.
const emit = defineEmits<{ run: [task: () => Promise<unknown>] }>();

const hostLabels = useHostLabels();
const writes = useAdeWrites();
const list = useTemplateRef<HTMLElement>('list');
const ids = computed(() => props.tasks.map((task) => task.id));

const status = (task: Task): TaskStatusDef => statusOf(task, props.statuses);

function facts(task: Task): string {
  const link = task.hostLink;
  return [task.jira?.key ?? '', link ? hostLabels.factOf(link) : ''].filter(Boolean).join(' · ');
}

function put(taskId: string, beforeId: string): void {
  emit('run', () =>
    writes.shelveTask.mutateAsync({
      taskId,
      shelf: props.shelf,
      beforeId,
      key: newIntentKey(),
    }),
  );
}

useSortableReorder(
  list,
  () => ids.value,
  (fromId, toId) => {
    const next = moveId(ids.value, fromId, toId);
    put(fromId, next[next.indexOf(fromId) + 1] ?? '');
  },
  {
    draggable: '[data-shelf-row]',
    handle: '[data-drag-handle]',
    direction: 'vertical',
    disabled: () => !props.canWrite,
    group: 'later-shelf',
    itemId: (el) => el.dataset.taskId ?? null,
    onAdd: (id, beforeId) => put(id, beforeId ?? ''),
  },
);
</script>

<template>
  <section :data-testid="`later-shelf-${shelf}`">
    <SectionHeading
      :label="shelf === 'later' ? t('common.later.label') : t('space.common.backlog.label')"
    />
    <ol ref="list" class="m-0 flex min-h-12 list-none flex-col p-0">
      <li
        v-for="task in tasks"
        :key="task.id"
        class="border-b border-border bg-bg"
        :data-task-id="task.id"
        data-shelf-row
        data-testid="later-item"
      >
        <div class="flex items-stretch">
          <RouterLink
            :to="{ name: 'task', params: { taskId: task.id } }"
            class="flex min-w-0 flex-1 items-start gap-3 px-3 py-3 text-left text-fg no-underline"
            data-testid="later-link"
          >
            <span class="flex min-w-0 flex-1 flex-col gap-0.5">
              <span class="text-kira-md">{{ task.title }}</span>
              <span class="flex flex-wrap items-center gap-x-2 text-kira-sm text-subtle">
                <AdeChip
                  v-if="status(task).id !== defaultStatus"
                  :label="status(task).name"
                  :color="status(task).color"
                  data-testid="later-status"
                />
                <span v-if="facts(task)">{{ facts(task) }}</span>
                <RelativeTime :at="task.createdAt" />
              </span>
            </span>
          </RouterLink>
          <span
            v-if="canWrite"
            class="flex size-touch shrink-0 touch-none items-center justify-center text-subtle"
            role="img"
            :aria-label="t('space.common.dragToReorder.aria')"
            data-drag-handle
            data-testid="later-handle"
          >
            <CodiconIcon name="gripper" :size="16" />
          </span>
        </div>
      </li>
      <li v-if="!tasks.length" class="px-3 py-4 text-kira-md text-subtle" data-testid="later-empty">
        {{
          shelf === 'later'
            ? t('mobile.later.laterEmpty.empty')
            : t('mobile.later.backlogEmpty.empty')
        }}
      </li>
    </ol>
  </section>
</template>
