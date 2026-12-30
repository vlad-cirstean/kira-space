<script setup lang="ts">
import AdeTaskStatus from '@ade/AdeTaskStatus.vue';
import { useHostLabels } from '@ade/hostLabels';
import type { Shelf } from '@ade/wire';
import CodiconIcon from '@theme/CodiconIcon.vue';
import InlineState from '@theme/components/InlineState.vue';
import { t } from '@theme/i18n';
import { rowMeta } from '@theme/lib/rowVariants';
import { moveId, useSortableReorder } from '@workbench/behaviour/sortableReorder';
import RelativeTime from '@workbench/components/RelativeTime.vue';
import { computed, useTemplateRef } from 'vue';
import PhoneSection from '../components/PhoneSection.vue';
import PhoneTaskCard from '../components/PhoneTaskCard.vue';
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
  <PhoneSection
    :data-testid="`later-shelf-${shelf}`"
    :label="shelf === 'later' ? t('common.later.label') : t('space.common.backlog.label')"
  >
    <ol ref="list" class="m-0 flex min-h-12 list-none flex-col gap-2 px-3 pb-1.5 pt-1">
      <li
        v-for="card in tasks"
        :key="card.task.id"
        :data-hue="card.hue"
        :data-task-id="card.task.id"
        data-shelf-row
        data-testid="later-item"
      >
        <PhoneTaskCard
          :task="card"
          link-testid="later-link"
          jira-testid="later-jira"
          :muted="card.task.kind === 'parked'"
        >
          <template #meta>
            <AdeTaskStatus
              :line="card.line"
              :waits="card.waits"
              :parked="card.task.kind === 'parked'"
            />
            <span v-if="facts(card)" class="text-subtle">{{ facts(card) }}</span>
            <span :class="rowMeta"><RelativeTime :at="card.task.createdAt" /></span>
          </template>
          <template v-if="canWrite" #handle>
            <span
              class="flex size-touch touch-none items-center justify-center text-subtle"
              role="img"
              :aria-label="t('space.common.dragToReorder.aria')"
              data-drag-handle
              data-testid="later-handle"
            >
              <CodiconIcon name="gripper" :size="16" />
            </span>
          </template>
        </PhoneTaskCard>
      </li>
      <li v-if="!tasks.length" data-testid="later-empty">
        <InlineState kind="empty">
          {{
            shelf === 'later'
              ? t('mobile.later.laterEmpty.empty')
              : t('mobile.later.backlogEmpty.empty')
          }}
        </InlineState>
      </li>
    </ol>
  </PhoneSection>
</template>
