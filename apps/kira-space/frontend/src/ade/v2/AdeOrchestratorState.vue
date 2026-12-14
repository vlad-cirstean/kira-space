<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import TextTooltip from '@theme/components/TextTooltip.vue';
import { Badge } from '@theme/components/ui/badge';
import { Button } from '@theme/components/ui/button';
import { t } from '@theme/i18n';
import { computed } from 'vue';
import { orchestratorStartable } from './board/taskLaunch';
import type { Task } from './wire';

// Requests queued for an orchestrator that is not listening, and Start while none runs; the down
// chip itself is a wait chip. `canStart` says the surface offers Start.
const props = defineProps<{ task: Task; canStart?: boolean }>();
const emit = defineEmits<{ start: [] }>();

const showStart = computed(() => props.canStart === true && orchestratorStartable(props.task));
const showWaiting = computed(
  () => props.task.orchestrator.waiting > 0 && props.task.orchestrator.state !== 'down',
);
</script>

<template>
  <span v-if="showStart || showWaiting" class="inline-flex items-center gap-1">
    <TextTooltip v-if="showWaiting" :text="t('space.ade.orchestrator.waiting.tooltip')">
      <Badge variant="warn" data-testid="ade-orchestrator-state">{{
        t('space.ade.orchestrator.waiting.label')
      }}</Badge>
    </TextTooltip>
    <TextTooltip v-if="showStart" :text="t('space.ade.orchestrator.start.tooltip')">
      <Button
        variant="toolbar"
        size="kira"
        data-testid="ade-orchestrator-start"
        @click.stop="emit('start')"
        ><CodiconIcon name="play" :size="13" />{{ t('common.action.start.label') }}</Button
      >
    </TextTooltip>
  </span>
</template>
