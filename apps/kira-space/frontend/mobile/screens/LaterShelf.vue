<script setup lang="ts">
import AdeTaskStatus from '@ade/AdeTaskStatus.vue';
import { useHostLabels } from '@ade/hostLabels';
import { TASK_KEY } from '@ade/plan/taskGrid';
import type { Shelf } from '@ade/wire';
import CodiconIcon from '@theme/CodiconIcon.vue';
import { bandStyle } from '@theme/colour';
import SectionHeading from '@theme/components/SectionHeading.vue';
import { t } from '@theme/i18n';
import { rowMeta, rowVariants } from '@theme/lib/rowVariants';
import { cn } from '@theme/lib/utils';
import { moveId, useSortableReorder } from '@workbench/behaviour/sortableReorder';
import RelativeTime from '@workbench/components/RelativeTime.vue';
import { computed, useTemplateRef } from 'vue';
import PhoneSessionsMark from '../components/PhoneSessionsMark.vue';
import { newIntentKey, useAdeWrites } from '../state/useAdeWrites';
import type { PhoneTask } from '../state/usePhoneBoard';

// Both shelves share a Sortable group, so a row can drop on the other.
const props = defineProps<{
  shelf: Shelf;
  tasks: readonly PhoneTask[];
  canWrite: boolean;
}>();
// The parent runs the write on its error surface.
const emit = defineEmits<{ run: [task: () => Promise<unknown>] }>();

const hostLabels = useHostLabels();
const writes = useAdeWrites();
const list = useTemplateRef<HTMLElement>('list');
const ids = computed(() => props.tasks.map((card) => card.task.id));

function facts({ task }: PhoneTask): string {
  const link = task.hostLink;
  return link ? hostLabels.factOf(link) : '';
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
    <div class="px-1.5 pt-3">
      <SectionHeading
        :label="shelf === 'later' ? t('common.later.label') : t('space.common.backlog.label')"
      />
    </div>
    <ol ref="list" class="m-0 flex min-h-12 list-none flex-col p-0">
      <li
        v-for="card in tasks"
        :key="card.task.id"
        :class="cn(rowVariants({ layout: 'double', banded: true }), 'whitespace-normal p-0')"
        :style="bandStyle(card.hue)"
        :data-hue="card.hue"
        :data-task-id="card.task.id"
        data-shelf-row
        data-testid="later-item"
      >
        <RouterLink
          :to="{ name: 'task', params: { taskId: card.task.id } }"
          class="flex min-h-touch min-w-0 flex-1 items-start gap-1.5 py-2 pl-3 text-left text-fg no-underline"
          data-testid="later-link"
        >
          <span class="inline-flex min-w-4.5 shrink-0 justify-center" data-testid="ade-row-lead">
            <PhoneSessionsMark v-if="card.sessions" :sessions="card.sessions" :size="16" />
          </span>
          <span class="flex min-w-0 flex-1 flex-col gap-0.5">
            <span class="flex items-start gap-1.5">
              <span
                :class="
                  cn(
                    'min-w-0 flex-1 text-kira-lg font-medium text-fg',
                    card.task.kind === 'parked' && 'text-muted-foreground',
                  )
                "
                >{{
                  card.title
                }}</span
              >
              <span v-if="card.jira" :class="TASK_KEY" class="leading-6" data-testid="later-jira">{{
                card.jira
              }}</span>
            </span>
            <span class="flex flex-wrap items-center gap-x-2 gap-y-0.5 text-kira-sm">
              <AdeTaskStatus
                :line="card.line"
                :waits="card.waits"
                :parked="card.task.kind === 'parked'"
              />
              <span v-if="facts(card)" class="text-subtle">{{ facts(card) }}</span>
              <span :class="rowMeta"><RelativeTime :at="card.task.createdAt" /></span>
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
