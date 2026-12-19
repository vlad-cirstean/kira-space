<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import StatusDot from '@theme/components/StatusDot.vue';
import TooltipDetails from '@theme/components/TooltipDetails.vue';
import TooltipIconButton from '@theme/components/TooltipIconButton.vue';
import { Tooltip, TooltipContent, TooltipTrigger } from '@theme/components/ui/tooltip';
import { t } from '@theme/i18n';
import { type StatusTone, TONE_TEXT } from '@theme/lib/statusTone';
import { computed } from 'vue';
import { TONE_TEXT_CLASS } from '../tones';
import PrStatusLines from './PrStatusLines.vue';
import { type PrStatus, prGlyph, prStateLabel, prStatusText } from './prGlyph';

// `button` opens it (branch row); `tooltip` is a hover glyph (task panel); `inline` shows lines as
// text where hover cannot reach (phone).
defineOptions({ inheritAttrs: false });

const props = withDefaults(
  defineProps<{
    status: PrStatus;
    variant: 'button' | 'tooltip' | 'inline';
    title?: string;
    baseRef?: string;
    ariaLabel?: string;
    testid?: string;
    linePrefix?: string;
  }>(),
  {
    title: undefined,
    baseRef: undefined,
    ariaLabel: undefined,
    testid: undefined,
    linePrefix: undefined,
  },
);
const emit = defineEmits<{ open: [] }>();

const model = computed(() => prGlyph(props.status));
const text = computed(() => prStatusText(props.status));
// The tooltip lists labelled rows; the inline text keeps the dotted pair.
type TooltipRow = NonNullable<InstanceType<typeof TooltipDetails>['$props']['rows']>[number];
const ROW_TONE_CLASS: Partial<Record<StatusTone, string>> = {
  error: TONE_TEXT.error,
  warn: TONE_TEXT.warn,
};
const tipRows = computed(() => {
  const state = props.status.state;
  const rows: TooltipRow[] = [
    {
      label: t('git.changeRequest.state.label'),
      key: 'state',
      value: prStateLabel(state),
      part: 'state',
      class: state === 'closed' || state === 'merged' ? toneClass.value : undefined,
    },
  ];
  if (props.baseRef) {
    rows.push({
      label: t('space.ade.pr.row.into.label'),
      key: 'base',
      value: props.baseRef,
      part: 'base',
      class: 'font-data',
    });
  }
  for (const l of model.value.lines) {
    rows.push({
      label: t(l.rowLabel),
      key: l.part,
      value: l.rowValue,
      part: l.part,
      class: ROW_TONE_CLASS[l.tone],
    });
  }
  return rows;
});
const stateLine = computed(() => {
  const state = prStateLabel(props.status.state);
  return props.baseRef
    ? t('common.dotPair.label', {
        first: state,
        second: t('space.ade.mainTab.prBase.label', { base: props.baseRef }),
      })
    : state;
});
const toneClass = computed(() => TONE_TEXT_CLASS[model.value.tone]);
const attrs = computed(() => ({
  'data-testid': props.testid,
  'data-pr-state': props.status.state,
  'data-tone': model.value.tone,
  'data-checks': model.value.checks?.key,
  'data-review': model.value.review ?? undefined,
  'data-mergeable': model.value.mergeable ?? undefined,
  'data-auto-merge': model.value.autoMerge ? 'true' : undefined,
  'data-comments': model.value.comments ?? undefined,
  'data-reviews': model.value.reviews ?? undefined,
}));
</script>

<template>
  <TooltipIconButton
    v-if="variant === 'button'"
    :icon="model.icon"
    :label="title ?? text"
    :aria-label="ariaLabel ?? text"
    size="inline"
    class="relative size-4.5 shrink-0"
    :class="toneClass"
    v-bind="attrs"
    @click.stop="emit('open')"
  >
    <TooltipDetails testid="pr-glyph-tip" :title="title" :rows="tipRows" />
    <template #badge>
      <StatusDot
        v-if="model.checks"
        class="absolute right-0 bottom-0"
        :tone="model.checks.dot"
        :pulse="model.checks.pending"
        aria-hidden="true"
      />
    </template>
  </TooltipIconButton>
  <Tooltip v-else-if="variant === 'tooltip'">
    <TooltipTrigger as-child>
      <span
        role="img"
        class="relative inline-flex size-4.5 shrink-0 items-center justify-center"
        :class="toneClass"
        :aria-label="text"
        v-bind="attrs"
      >
        <CodiconIcon :name="model.icon" :size="13" />
        <StatusDot
          v-if="model.checks"
          class="absolute right-0 bottom-0"
          :tone="model.checks.dot"
          :pulse="model.checks.pending"
          aria-hidden="true"
        />
      </span>
    </TooltipTrigger>
    <TooltipContent>
      <TooltipDetails testid="pr-glyph-tip" :rows="tipRows" />
    </TooltipContent>
  </Tooltip>
  <span v-else class="flex min-w-0 items-start gap-2 text-kira-sm" v-bind="attrs">
    <span
      class="relative inline-flex size-4.5 shrink-0 items-center justify-center"
      :class="toneClass"
      aria-hidden="true"
    >
      <CodiconIcon :name="model.icon" :size="13" />
      <StatusDot
        v-if="model.checks"
        class="absolute right-0 bottom-0"
        :tone="model.checks.dot"
        :pulse="model.checks.pending"
      />
    </span>
    <span class="flex min-w-0 flex-wrap gap-x-2 gap-y-0.5">
      <span data-part="state">{{ stateLine }}</span>
      <PrStatusLines :lines="model.lines" tinted :line-prefix="linePrefix" />
    </span>
  </span>
</template>
