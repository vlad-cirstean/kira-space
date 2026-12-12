<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import SectionHeading from '@theme/components/SectionHeading.vue';
import TextTooltip from '@theme/components/TextTooltip.vue';
import { Badge } from '@theme/components/ui/badge';
import { Progress } from '@theme/components/ui/progress';
import { t } from '@theme/i18n';
import { rowMeta } from '@theme/lib/rowVariants';
import type { TimelineStep } from '../wire';
import { STEP_MARKS } from './stepMarks';

// Read-only step rail; props only, so the phone shares it. Depth 0 renders the header and lays
// steps out in columns as wide as the container allows; a step's substeps render through this
// component again, nested in the parent row's name column.
const props = withDefaults(
  defineProps<{
    steps: readonly TimelineStep[];
    depth?: number;
    path?: string;
    total?: { closed: number; total: number };
  }>(),
  { depth: 0, path: '', total: undefined },
);

const pathOf = (i: number): string => (props.path ? `${props.path}.${i + 1}` : String(i + 1));
</script>

<template>
  <div :class="depth === 0 ? 'flex min-w-0 flex-col gap-1' : 'contents'">
    <SectionHeading v-if="depth === 0" flush :label="t('space.ade.workflows.tabs.steps.label')">
      <template v-if="(total && total.total > 0) || $slots.actions">
        <template v-if="total && total.total > 0">
          <span class="text-kira-sm tabular-nums" data-testid="ade-step-rail-total">{{
            t('space.ade.timeline.total.label', total)
          }}</span>
          <Progress class="w-24" :model-value="(total.closed / total.total) * 100" />
        </template>
        <slot name="actions" />
      </template>
    </SectionHeading>
    <ol
      class="m-0 list-none p-0"
      :class="
        depth === 0
          ? 'grid grid-cols-[repeat(auto-fill,minmax(min(16rem,100%),1fr))] items-start gap-x-3 gap-y-0.5'
          : 'col-start-3 mt-0.5 flex flex-col border-l border-border pl-2'
      "
      :aria-label="t('space.ade.workflows.tabs.steps.label')"
      :data-testid="depth === 0 ? 'ade-step-rail' : 'ade-step-rail-sub'"
    >
      <li
        v-for="(s, i) in steps"
        :key="s.name"
        class="grid grid-cols-[auto_auto_minmax(0,1fr)] items-start gap-x-1.5 rounded-kira-sm"
        :class="[
          depth === 0 ? 'px-1.5 py-1' : 'px-1 py-0.5 text-kira-sm',
          s.mark === 'current' ? 'bg-field' : '',
        ]"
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
        <span class="flex h-lh items-center" :class="STEP_MARKS[s.mark].tone">
          <CodiconIcon :name="STEP_MARKS[s.mark].icon" :size="depth === 0 ? 13 : 12" />
          <span class="sr-only" data-testid="ade-step-rail-state">{{
            t(STEP_MARKS[s.mark].label)
          }}</span>
        </span>
        <span class="text-right" :class="rowMeta">{{ i + 1 }}</span>
        <span class="flex min-w-0 flex-wrap items-center gap-x-1.5 gap-y-0.5 break-words">
          <TextTooltip :text="s.goal ?? ''">
            <span
              :class="[
                depth === 0 ? 'font-medium' : '',
                STEP_MARKS[s.mark].dim ? 'text-muted-foreground' : 'text-fg',
              ]"
              data-testid="ade-step-rail-name"
              >{{
                s.name
              }}</span
            >
          </TextTooltip>
          <span
            v-if="s.steps?.length"
            :class="rowMeta"
            class="tabular-nums"
            data-testid="ade-step-rail-progress"
            >{{ s.closed }}/{{ s.steps.length }}</span
          >
          <Badge v-if="s.repeats > 1">{{
            t('space.ade.timeline.repeats.label', { count: s.repeats })
          }}</Badge>
          <TextTooltip
            v-if="s.onFail"
            :text="t('space.ade.timeline.onFail.label', { step: s.onFail })"
          >
            <span
              class="inline-flex items-center gap-0.5 whitespace-nowrap"
              :class="rowMeta"
              data-testid="ade-step-rail-on-fail"
            >
              <CodiconIcon name="reply" :size="12" />
              <span class="sr-only">{{
                t('space.ade.timeline.onFail.label', { step: s.onFail })
              }}</span>
              <span aria-hidden="true">{{ s.onFail }}</span>
            </span>
          </TextTooltip>
        </span>
        <span v-if="s.reason" class="col-start-3 text-kira-sm text-muted-foreground break-words">{{
          s.reason
        }}</span>
        <span
          v-if="s.mark === 'current' && s.goal"
          class="col-start-3 text-kira-sm text-muted-foreground break-words"
          >{{
            s.goal
          }}</span
        >
        <AdeStepRail v-if="s.steps?.length" :steps="s.steps" :depth="depth + 1" :path="pathOf(i)" />
      </li>
    </ol>
  </div>
</template>
