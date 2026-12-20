<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import TooltipDetails from '@theme/components/TooltipDetails.vue';
import { Badge } from '@theme/components/ui/badge';
import { Tooltip, TooltipContent, TooltipTrigger } from '@theme/components/ui/tooltip';
import { t } from '@theme/i18n';
import { computed } from 'vue';
import { type NeedsItem, needsKindLabel, statusChips } from './board/needsYou';
import type { StepLine } from './board/stepLine';

// A task's status cell: the step it is on, then up to three distinct wait chips, most urgent
// first, then `+N`. With no step and no wait a parked task reads "No git tracking". A watch icon
// marks a typed waiting line; its text sits in the tooltip with every wait. `waits` arrive most
// urgent first. Read-only: the step follows the agent and the waiting line is edited in the panel.
const props = defineProps<{ line: StepLine; waits: readonly NeedsItem[]; parked?: boolean }>();

const shown = computed(() => statusChips(props.waits));
const first = computed(() => shown.value.chips[0]);
const extra = computed(() => shown.value.chips.slice(1));
const parkedLabel = computed(() =>
  props.parked && !props.line.step && !first.value ? t('space.ade.board.noTracking.label') : '',
);
const rows = computed(() =>
  props.waits.map((w) => ({
    label: needsKindLabel(w.kind),
    key: w.id,
    value: w.subject || w.what,
    class: w.subject ? 'font-data' : undefined,
  })),
);
const hint = computed(() =>
  props.line.waitingOn
    ? t('space.ade.waitingOn.what.label', { what: props.line.waitingOn })
    : undefined,
);
const hasTip = computed(() => !!(props.line.step || rows.value.length || hint.value));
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
            v-if="first"
            :variant="first.tone"
            class="min-w-0 truncate"
            data-testid="ade-task-status"
            :data-kind="first.kind"
            :data-tone="first.tone"
            >{{
              first.label
            }}</Badge
          >
          <Badge
            v-else-if="parkedLabel"
            class="min-w-0 truncate text-muted-foreground"
            data-testid="ade-task-status"
            data-kind="parked"
            data-tone=""
            >{{
              parkedLabel
            }}</Badge
          >
          <Badge
            v-for="c in extra"
            :key="c.kind"
            :variant="c.tone"
            class="min-w-0 truncate"
            data-testid="ade-task-status-extra"
            :data-kind="c.kind"
            :data-tone="c.tone"
            >{{
              c.label
            }}</Badge
          >
          <Badge v-if="shown.more" class="shrink-0" data-testid="ade-task-status-more"
            >+{{ shown.more }}</Badge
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
        <TooltipDetails :title="line.step || undefined" :hint="hint" :rows="rows" />
      </TooltipContent>
    </Tooltip>
  </span>
</template>
