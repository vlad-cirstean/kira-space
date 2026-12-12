<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import TextTooltip from '@theme/components/TextTooltip.vue';
import { Badge } from '@theme/components/ui/badge';
import { t } from '@theme/i18n';
import type { TimelineStep } from '../wire';
import { STEP_MARKS } from './stepMarks';

// Read-only step rail; props only, so the phone shares it. A step's substeps render through this
// component again, one level down, always vertical.
const props = withDefaults(
  defineProps<{
    steps: readonly TimelineStep[];
    orientation?: 'horizontal' | 'vertical';
    depth?: number;
    path?: string;
    total?: { closed: number; total: number };
  }>(),
  { orientation: 'horizontal', depth: 0, path: '', total: undefined },
);

const pathOf = (i: number): string => (props.path ? `${props.path}.${i + 1}` : String(i + 1));
</script>

<template>
  <div class="flex min-w-0 flex-col gap-1">
    <ol
      class="m-0 flex list-none p-0 text-kira-sm"
      :class="[
        orientation === 'horizontal' ? 'flex-wrap items-start gap-x-4 gap-y-1' : 'flex-col gap-1.5',
        depth > 0 ? 'pl-4' : '',
      ]"
      :aria-label="t('space.ade.workflows.tabs.steps.label')"
      :data-testid="depth === 0 ? 'ade-step-rail' : 'ade-step-rail-sub'"
    >
      <li
        v-for="(s, i) in steps"
        :key="s.name"
        class="flex min-w-0 flex-col"
        :aria-current="s.mark === 'current' ? 'step' : undefined"
        data-testid="ade-step-rail-item"
        :data-depth="depth"
        :data-path="pathOf(i)"
        :data-mark="STEP_MARKS[s.mark].text"
        :data-n="i + 1"
        :data-repeats="s.repeats"
        :data-on-fail="s.onFail ?? ''"
        :data-reason="s.reason ?? ''"
        :data-progress="s.steps?.length ? `${s.closed}/${s.steps.length}` : ''"
      >
        <span class="flex min-w-0 items-center gap-1" :class="STEP_MARKS[s.mark].tone">
          <CodiconIcon :name="STEP_MARKS[s.mark].icon" :size="13" />
          <span class="sr-only">{{ t(STEP_MARKS[s.mark].label) }}</span>
          <span class="text-muted-foreground">{{ i + 1 }}</span>
          <TextTooltip :text="orientation === 'horizontal' ? (s.goal ?? '') : ''">
            <span
              class="truncate"
              :class="s.mark === 'current' ? 'font-medium' : ''"
              data-testid="ade-step-rail-name"
              >{{
                s.name
              }}</span
            >
          </TextTooltip>
          <Badge v-if="s.repeats > 1">{{
            t('space.ade.timeline.repeats.label', { count: s.repeats })
          }}</Badge>
          <Badge v-if="s.mark === 'added'">{{ t('common.added.status') }}</Badge>
          <span v-if="s.steps?.length" class="text-muted-foreground">{{
            t('space.ade.timeline.progress.label', { closed: s.closed, total: s.steps.length })
          }}</span>
        </span>
        <span v-if="s.onFail" class="text-muted-foreground">{{
          t('space.ade.timeline.onFail.label', { step: s.onFail })
        }}</span>
        <span v-if="s.reason" class="text-muted-foreground">{{ s.reason }}</span>
        <span v-if="orientation === 'vertical' && s.goal" class="text-muted-foreground">{{
          s.goal
        }}</span>
        <AdeStepRail
          v-if="s.steps?.length"
          :steps="s.steps"
          orientation="vertical"
          :depth="depth + 1"
          :path="pathOf(i)"
        />
      </li>
    </ol>
    <span
      v-if="total && total.total > 0"
      class="text-kira-sm text-muted-foreground"
      data-testid="ade-step-rail-total"
      >{{
        t('space.ade.timeline.total.label', total)
      }}</span
    >
  </div>
</template>
