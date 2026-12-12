<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import TextTooltip from '@theme/components/TextTooltip.vue';
import { Badge } from '@theme/components/ui/badge';
import { t } from '@theme/i18n';
import type { TimelineStep } from '../wire';
import { STEP_MARKS } from './stepMarks';

// Read-only step rail; props only, so the phone shares it.
withDefaults(
  defineProps<{ steps: readonly TimelineStep[]; orientation?: 'horizontal' | 'vertical' }>(),
  { orientation: 'horizontal' },
);
</script>

<template>
  <ol
    class="m-0 flex list-none p-0 text-kira-sm"
    :class="orientation === 'horizontal' ? 'flex-wrap gap-x-3 gap-y-1' : 'flex-col gap-1.5'"
    :aria-label="t('space.ade.workflows.tabs.steps.label')"
    data-testid="ade-step-rail"
  >
    <li
      v-for="(s, i) in steps"
      :key="s.name"
      class="flex min-w-0 flex-col"
      :aria-current="s.mark === 'current' ? 'step' : undefined"
      data-testid="ade-step-rail-item"
      :data-mark="STEP_MARKS[s.mark].text"
      :data-n="i + 1"
      :data-repeats="s.repeats"
      :data-on-fail="s.onFail ?? ''"
    >
      <span class="flex min-w-0 items-center gap-1" :class="STEP_MARKS[s.mark].tone">
        <CodiconIcon :name="STEP_MARKS[s.mark].icon" :size="13" />
        <span class="sr-only">{{ t(STEP_MARKS[s.mark].label) }}</span>
        <span class="text-muted-foreground">{{ i + 1 }}</span>
        <TextTooltip :text="orientation === 'horizontal' ? (s.goal ?? '') : ''">
          <span class="truncate" :class="s.mark === 'current' ? 'font-medium' : ''">{{
            s.name
          }}</span>
        </TextTooltip>
        <Badge v-if="s.repeats > 1">{{
          t('space.ade.timeline.repeats.label', { count: s.repeats })
        }}</Badge>
        <Badge v-if="s.mark === 'added'">{{ t('common.added.status') }}</Badge>
      </span>
      <span v-if="s.onFail" class="text-muted-foreground">{{
        t('space.ade.timeline.onFail.label', { step: s.onFail })
      }}</span>
      <span v-if="orientation === 'vertical' && s.goal" class="text-muted-foreground">{{
        s.goal
      }}</span>
    </li>
  </ol>
</template>
