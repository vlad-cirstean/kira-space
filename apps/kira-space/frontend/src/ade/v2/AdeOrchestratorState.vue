<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import TextTooltip from '@theme/components/TextTooltip.vue';
import { Badge } from '@theme/components/ui/badge';
import { Button } from '@theme/components/ui/button';
import { t } from '@theme/i18n';
import { computed } from 'vue';
import type { Task } from './wire';

// Where Kira requests stand: queued for an orchestrator that is not listening, or no orchestrator.
const props = defineProps<{ task: Task; canStart?: boolean }>();
const emit = defineEmits<{ start: [] }>();

const down = computed(() => props.task.orchestrator.state === 'down');
const waiting = computed(() => props.task.orchestrator.waiting > 0);
</script>

<template>
  <span v-if="down || waiting" class="inline-flex items-center gap-1">
    <TextTooltip
      :text="
        down
          ? t('space.ade.orchestrator.down.tooltip')
          : t('space.ade.orchestrator.waiting.tooltip')
      "
    >
      <Badge variant="warn" data-testid="ade-orchestrator-state">{{
        down ? t('space.ade.orchestrator.down.label') : t('space.ade.orchestrator.waiting.label')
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
