<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import TextTooltip from '@theme/components/TextTooltip.vue';
import { Badge } from '@theme/components/ui/badge';
import { Button } from '@theme/components/ui/button';
import { t } from '@theme/i18n';
import { computed } from 'vue';
import type { Task } from './wire';

// Requests queued for an orchestrator that is not listening, or Start for one that is down; the
// down chip itself is a wait chip.
const props = defineProps<{ task: Task; canStart?: boolean }>();
const emit = defineEmits<{ start: [] }>();

const down = computed(() => props.task.orchestrator.state === 'down');
const waiting = computed(() => props.task.orchestrator.waiting > 0);
</script>

<template>
  <span v-if="down ? canStart : waiting" class="inline-flex items-center gap-1">
    <TextTooltip v-if="!down" :text="t('space.ade.orchestrator.waiting.tooltip')">
      <Badge variant="warn" data-testid="ade-orchestrator-state">{{
        t('space.ade.orchestrator.waiting.label')
      }}</Badge>
    </TextTooltip>
    <Button
      v-if="down && canStart"
      variant="toolbar"
      size="kira"
      data-testid="ade-orchestrator-start"
      @click="emit('start')"
      ><CodiconIcon name="play" :size="13" />{{ t('common.action.start.label') }}</Button
    >
  </span>
</template>
