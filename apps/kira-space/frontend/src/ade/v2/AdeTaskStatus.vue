<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import TooltipDetails from '@theme/components/TooltipDetails.vue';
import { Badge } from '@theme/components/ui/badge';
import { Tooltip, TooltipContent, TooltipTrigger } from '@theme/components/ui/tooltip';
import { t } from '@theme/i18n';
import { computed } from 'vue';
import type { StepLine } from './board/stepLine';

// A task's status cell: the step it is on, "No git tracking" for a parked task with none, and a
// watch icon marking a typed waiting line, whose text sits in the tooltip. Read-only: the step
// follows the agent and the waiting line is edited in the panel.
const props = defineProps<{ line: StepLine; parked?: boolean }>();

const parkedLabel = computed(() =>
  props.parked && !props.line.step ? t('space.ade.board.noTracking.label') : '',
);
const hint = computed(() =>
  props.line.waitingOn
    ? t('space.ade.waitingOn.what.label', { what: props.line.waitingOn })
    : undefined,
);
const hasTip = computed(() => !!(props.line.step || hint.value));
</script>

<template>
  <span class="inline-flex min-w-0 items-center gap-1.5" data-testid="ade-status-cell">
    <Tooltip :disabled="!hasTip">
      <TooltipTrigger as-child>
        <span class="flex min-w-0 items-center gap-1">
          <span
            v-if="line.step"
            class="max-w-[20ch] shrink-0 truncate text-kira-sm text-fg"
            data-testid="ade-task-step"
            >{{
              line.step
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
          <CodiconIcon
            v-if="line.waitingOn"
            name="watch"
            :size="12"
            class="shrink-0 text-muted-foreground"
            data-testid="ade-task-waiting-on"
          />
        </span>
      </TooltipTrigger>
      <TooltipContent>
        <TooltipDetails :title="line.step || undefined" :hint="hint" />
      </TooltipContent>
    </Tooltip>
  </span>
</template>
