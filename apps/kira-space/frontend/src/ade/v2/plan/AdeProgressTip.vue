<script setup lang="ts">
import TooltipDetails from '@theme/components/TooltipDetails.vue';
import { Tooltip, TooltipContent, TooltipTrigger } from '@theme/components/ui/tooltip';
import { computed } from 'vue';
import type { CardModel } from './usePlanModel';

// One tooltip for a task's step segments and percent: workflow name, a row per step.
const props = defineProps<{ card: CardModel }>();
const rows = computed(() =>
  props.card.progress.tipRows.map((r) => ({
    label: r.label,
    value: r.value,
    class: r.current ? 'font-medium text-fg' : undefined,
  })),
);
</script>

<template>
  <Tooltip>
    <TooltipTrigger as-child><slot /></TooltipTrigger>
    <TooltipContent>
      <TooltipDetails :title="card.workflow?.name || card.task.workflowId" :rows="rows" />
    </TooltipContent>
  </Tooltip>
</template>
