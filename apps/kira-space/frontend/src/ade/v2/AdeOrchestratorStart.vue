<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import TextTooltip from '@theme/components/TextTooltip.vue';
import { Button } from '@theme/components/ui/button';
import { t } from '@theme/i18n';
import { orchestratorStartable } from './board/taskLaunch';
import type { Task } from './wire';

// Start while the task's orchestrator is off.
defineProps<{ task: Task }>();
const emit = defineEmits<{ start: [] }>();
</script>

<template>
  <TextTooltip v-if="orchestratorStartable(task)" :text="t('space.ade.orchestrator.start.tooltip')">
    <Button
      variant="toolbar"
      size="kira"
      data-testid="ade-orchestrator-start"
      @click.stop="emit('start')"
      ><CodiconIcon name="play" :size="13" />{{ t('common.action.start.label') }}</Button
    >
  </TextTooltip>
</template>
