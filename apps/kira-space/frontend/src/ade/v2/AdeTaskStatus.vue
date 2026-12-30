<script setup lang="ts">
import TooltipDetails from '@theme/components/TooltipDetails.vue';
import { Badge } from '@theme/components/ui/badge';
import { Tooltip, TooltipContent, TooltipTrigger } from '@theme/components/ui/tooltip';
import { t } from '@theme/i18n';
import { computed } from 'vue';
import type { StepLine } from './board/stepLine';

// A task's status cell: the step it is on, its status in plain words and "No git tracking" for a
// parked task with no step. Read-only: the step follows the agent, the status is edited in the
// panel. The step alone gives way to the width.
const props = defineProps<{ line: StepLine; parked?: boolean }>();

const parkedLabel = computed(() =>
  props.parked && !props.line.step ? t('space.ade.board.noTracking.label') : '',
);
const rows = computed(() =>
  props.line.status
    ? [{ label: t('common.field.status.label'), value: props.line.status }]
    : undefined,
);
const hasTip = computed(() => !!(props.line.step || rows.value));
</script>

<template>
  <span class="inline-flex min-w-0 items-center gap-1.5" data-testid="ade-status-cell">
    <Tooltip :disabled="!hasTip">
      <TooltipTrigger as-child>
        <span class="flex min-w-0 items-center gap-1">
          <span
            v-if="line.step"
            class="min-w-0 max-w-[20ch] truncate text-kira-sm text-fg"
            data-testid="ade-task-step"
            >{{
              line.step
            }}</span
          >
          <span
            v-if="line.step && line.status"
            class="shrink-0 text-muted-foreground"
            aria-hidden="true"
            >·</span
          >
          <span
            v-if="line.status"
            class="max-w-[20ch] shrink-0 truncate text-kira-sm font-medium text-fg"
            data-testid="ade-task-status-text"
            >{{
              line.status
            }}</span
          >
          <Badge
            v-if="parkedLabel"
            class="min-w-0 truncate text-muted-foreground"
            data-testid="ade-task-status"
            data-kind="parked"
            data-tone=""
            >{{
              parkedLabel
            }}</Badge
          >
        </span>
      </TooltipTrigger>
      <TooltipContent>
        <TooltipDetails :title="line.step || undefined" :rows="rows" />
      </TooltipContent>
    </Tooltip>
  </span>
</template>
