<script setup lang="ts">
import TooltipDetails from '@theme/components/TooltipDetails.vue';
import { Button } from '@theme/components/ui/button';
import { Tooltip, TooltipContent, TooltipTrigger } from '@theme/components/ui/tooltip';
import { t } from '@theme/i18n';
import { formatDateTime, formatRelative } from '@workbench/behaviour/format';
import { computed } from 'vue';
import { type AskItem, needsActionLabel, needsKindLabel } from '../board/needsYou';
import { SOLID_CLASS } from '../tones';
import { useAttentionAction } from './useAttentionAction';
import { usePlanModel } from './usePlanModel';

// `tip` is what the row needs; `item` adds the kind, wait and what a click does.
const props = defineProps<{ tip: string; item?: AskItem | null }>();
const { perform, busy } = useAttentionAction();
const { now } = usePlanModel();

function onClick(): void {
  if (props.item) void perform(props.item);
}

const title = computed(() =>
  props.item ? needsKindLabel(props.item.kind) : t('common.needsYou.status'),
);
const rows = computed(() => {
  const item = props.item;
  if (!item) return [];
  const out: { label: string; value: string }[] = [];
  if (item.ageMs !== null) {
    const at = now.value.getTime() - item.ageMs;
    out.push({
      label: t('space.ade.rowTip.waitingSince.label'),
      value: t('common.dotPair.label', {
        first: formatRelative(at, now.value.getTime()),
        second: formatDateTime(at),
      }),
    });
  }
  out.push({ label: t('space.ade.rowTip.onClick.label'), value: needsActionLabel(item.action) });
  return out;
});
const hintParts = computed(() =>
  props.item?.detail ? [props.tip, '\n', props.item.detail] : [props.tip],
);
</script>

<template>
  <Tooltip>
    <TooltipTrigger as-child>
      <Button
        size="inline"
        type="button"
        variant="toolbar"
        :aria-label="t('common.needsYou.status')"
        class="size-4.5 rounded-full border-0 p-0 text-kira-sm font-medium"
        :class="SOLID_CLASS.amber"
        :pending="busy"
        data-testid="ade-attention"
        @click.stop="onClick"
        >!</Button
      >
    </TooltipTrigger>
    <TooltipContent>
      <TooltipDetails :title="title" :rows="rows" :hint-parts="hintParts" />
    </TooltipContent>
  </Tooltip>
</template>
