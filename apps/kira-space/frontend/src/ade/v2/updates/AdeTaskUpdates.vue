<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import SectionHeading from '@theme/components/SectionHeading.vue';
import { Button } from '@theme/components/ui/button';
import { PopoverList } from '@theme/components/ui/popover';
import { t } from '@theme/i18n';
import { rowMeta, rowVariants } from '@theme/lib/rowVariants';
import { computed } from 'vue';
import { useMarkTrackedSeen } from './queries';
import { useTaskUpdates } from './useTaskUpdates';

const props = defineProps<{ taskId: string }>();

const { byTask, describe, markArgs } = useTaskUpdates();
const markSeen = useMarkTrackedSeen();
const updates = computed(() => byTask.value.get(props.taskId) ?? []);

function seen(itemKeys: string[]): void {
  markSeen.mutate(markArgs(props.taskId, itemKeys));
}
</script>

<template>
  <div v-if="updates.length" data-testid="ade-task-updates">
    <SectionHeading :label="t('space.ade.updates.strip.title')" :count="updates.length">
      <Button
        variant="toolbar"
        size="kira"
        data-testid="ade-task-updates-seen-all"
        @click="seen([])"
        ><CodiconIcon name="check" :size="13" />
        {{ t('space.ade.updates.markAllSeen.label') }}</Button
      >
    </SectionHeading>
    <PopoverList>
      <div
        v-for="u in updates"
        :key="u.itemKey"
        :class="rowVariants()"
        :data-testid="`ade-task-update-${u.itemKey}`"
      >
        <span class="min-w-0 flex-1 truncate" :class="rowMeta">{{ describe(u) }}</span>
        <Button
          variant="toolbar"
          size="kira"
          :data-testid="`ade-task-update-seen-${u.itemKey}`"
          @click="seen([u.itemKey])"
          ><CodiconIcon name="check" :size="13" />
          {{ t('space.ade.updates.markSeen.label') }}</Button
        >
      </div>
    </PopoverList>
  </div>
</template>
