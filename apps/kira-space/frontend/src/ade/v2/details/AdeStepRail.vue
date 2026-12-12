<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import SectionHeading from '@theme/components/SectionHeading.vue';
import TextTooltip from '@theme/components/TextTooltip.vue';
import { Badge } from '@theme/components/ui/badge';
import { Progress } from '@theme/components/ui/progress';
import { t } from '@theme/i18n';
import CatalogText from '@theme/i18n/CatalogText.vue';
import { rowMeta } from '@theme/lib/rowVariants';
import type { TimelineStep } from '../wire';
import { STEP_MARKS } from './stepMarks';

// Read-only step rail; props only, so the phone shares it. Depth 0 is a vertical stepper on one
// rail line; a step's substeps render through this component as tiles, beside the title once the
// rail container is wide (`@2xl`), under it otherwise. Rows carry no vertical padding or gap: the
// connector segments inside each marker column meet to form the line.
const props = withDefaults(
  defineProps<{
    steps: readonly TimelineStep[];
    depth?: number;
    path?: string;
    total?: { closed: number; total: number };
    parentCurrent?: boolean;
    /** The picked playbook exists; without it nothing is off playbook. */
    playbookFound?: boolean;
  }>(),
  { depth: 0, path: '', total: undefined, parentCurrent: false, playbookFound: false },
);

const pathOf = (i: number): string => (props.path ? `${props.path}.${i + 1}` : String(i + 1));

const onFailIndex = (s: TimelineStep): number =>
  s.onFail ? props.steps.findIndex((o) => o.name === s.onFail) + 1 : 0;

const offPlaybook = (s: TimelineStep): boolean => props.playbookFound && !!s.offPlaybook;

const tileTone = (s: TimelineStep): string => {
  if (s.mark === 'failed') return 'border-error bg-transparent';
  if (STEP_MARKS[s.mark].dim) return 'border-dashed border-border bg-transparent';
  return props.parentCurrent ? 'border-border bg-elevated' : 'border-border bg-transparent';
};

const nameTone = (s: TimelineStep): string => {
  if (s.mark === 'current') return 'text-info';
  return STEP_MARKS[s.mark].dim ? 'text-muted-foreground' : 'text-fg';
};
</script>

<template>
  <div :class="depth === 0 ? '@container flex min-w-0 flex-col gap-1' : 'contents'">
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
          ? 'flex flex-col'
          : 'grid auto-rows-fr grid-cols-[repeat(auto-fill,minmax(9rem,1fr))] gap-1'
      "
      :aria-label="t('space.ade.workflows.tabs.steps.label')"
      :data-testid="depth === 0 ? 'ade-step-rail' : 'ade-step-rail-sub'"
    >
      <li
        v-for="(s, i) in steps"
        :key="s.name"
        :class="
          depth === 0
            ? [
                'grid grid-cols-[1.5rem_minmax(0,1fr)] gap-x-2 px-1.5',
                s.mark === 'current' ? 'rounded-kira bg-field ring-1 ring-inset ring-info/25' : '',
              ]
            : 'flex'
        "
        :aria-current="s.mark === 'current' ? 'step' : undefined"
        data-testid="ade-step-rail-item"
        :data-depth="depth"
        :data-path="pathOf(i)"
        :data-mark="STEP_MARKS[s.mark].text"
        :data-n="i + 1"
        :data-repeats="s.repeats"
        :data-on-fail="s.onFail ?? ''"
        :data-reason="s.reason ?? ''"
        :data-off-playbook="offPlaybook(s) ? 'true' : undefined"
        :data-divergence="s.divergence || undefined"
        :data-progress="s.steps?.length ? `${s.closed}/${s.steps.length}` : ''"
      >
        <template v-if="depth === 0">
          <div class="flex flex-col items-center">
            <span
              class="w-px"
              aria-hidden="true"
              :class="[
                s.mark === 'current' ? 'h-1.5' : 'h-1',
                i === 0 ? 'invisible' : '',
                steps[i - 1]?.mark === 'done' ? 'bg-ok' : 'bg-border',
              ]"
            />
            <span
              class="flex size-6 shrink-0 items-center justify-center rounded-full border"
              :class="STEP_MARKS[s.mark].marker"
            >
              <CodiconIcon v-if="s.mark !== 'pending'" :name="STEP_MARKS[s.mark].icon" :size="13" />
              <span class="sr-only" data-testid="ade-step-rail-state">{{
                t(STEP_MARKS[s.mark].label)
              }}</span>
            </span>
            <span
              class="w-px flex-1"
              aria-hidden="true"
              :class="[
                i === steps.length - 1 ? 'invisible' : '',
                s.mark === 'done' ? 'bg-ok' : 'bg-border',
              ]"
            />
          </div>
          <div
            class="grid min-w-0 items-start gap-x-3 gap-y-1"
            :class="[
              s.mark === 'current' ? 'py-1.5' : 'py-1',
              s.steps?.length ? '@2xl:grid-cols-[13rem_minmax(0,1fr)]' : '',
            ]"
          >
            <div class="flex min-w-0 flex-wrap items-center gap-x-1.5 gap-y-0.5">
              <span
                class="inline-flex min-h-6 items-center text-kira-lg tabular-nums"
                :class="s.mark === 'current' ? 'text-info' : 'text-muted-foreground'"
                >{{
                  i + 1
                }}</span
              >
              <span
                class="inline-flex min-h-6 items-center text-kira-lg font-medium break-words"
                :class="nameTone(s)"
                data-testid="ade-step-rail-name"
                >{{
                  s.name
                }}</span
              >
              <Badge
                v-if="offPlaybook(s)"
                variant="warn"
                data-testid="ade-step-rail-off-playbook"
                >{{
                  t('space.ade.timeline.offPlaybook.label')
                }}</Badge
              >
              <TextTooltip v-if="s.divergence" :text="s.divergence">
                <Badge class="hidden @2xl:inline-flex" data-testid="ade-step-rail-divergence">{{
                  t('space.ade.timeline.divergenceAccepted.label')
                }}</Badge>
              </TextTooltip>
              <span
                v-if="s.divergence"
                class="basis-full break-words text-kira-sm text-muted-foreground @2xl:hidden"
                data-testid="ade-step-rail-divergence-line"
                ><span class="font-medium">{{
                  t('space.ade.timeline.divergenceAccepted.label')
                }}</span>
                {{ s.divergence }}</span
              >
              <span
                class="flex-wrap items-center text-kira-sm empty:hidden"
                :class="
                  s.mark === 'current'
                    ? 'order-2 flex basis-full gap-x-3 gap-y-0.5'
                    : 'inline-flex gap-x-1.5 gap-y-0.5'
                "
              >
                <Progress
                  v-if="s.mark === 'current' && s.steps?.length"
                  class="w-24"
                  :model-value="(s.closed / s.steps.length) * 100"
                />
                <span
                  v-if="s.steps?.length"
                  class="tabular-nums"
                  :class="rowMeta"
                  data-testid="ade-step-rail-progress"
                  >{{ s.closed }}/{{ s.steps.length }}</span
                >
                <Badge v-if="s.repeats > 1">{{
                  t('space.ade.timeline.repeats.label', { count: s.repeats })
                }}</Badge>
                <span
                  v-if="s.onFail"
                  class="inline-flex items-center gap-1 text-muted-foreground"
                  data-testid="ade-step-rail-on-fail"
                >
                  <CodiconIcon name="reply" :size="12" />
                  <CatalogText k="space.ade.timeline.onFail.label">
                    <template #step
                      ><span class="font-medium text-fg"
                        >{{ onFailIndex(s) ? `${onFailIndex(s)} ` : '' }}{{ s.onFail }}</span
                      ></template
                    >
                  </CatalogText>
                </span>
              </span>
              <span
                v-if="s.mark === 'current' ? s.goal : (s.reason ?? s.goal)"
                class="basis-full break-words text-muted-foreground"
                :class="s.mark === 'current' ? 'order-1 text-kira-md' : 'text-kira-sm'"
                >{{
                  s.mark === 'current' ? s.goal : (s.reason ?? s.goal)
                }}</span
              >
            </div>
            <AdeStepRail
              v-if="s.steps?.length"
              :steps="s.steps"
              :depth="depth + 1"
              :path="pathOf(i)"
              :parent-current="s.mark === 'current'"
              :playbook-found="playbookFound"
            />
          </div>
        </template>
        <div
          v-else
          class="grid w-full grid-cols-[auto_auto_minmax(0,1fr)] items-baseline gap-x-1.5 rounded-kira-sm border px-2 py-1"
          :class="tileTone(s)"
        >
          <span class="flex items-center" :class="STEP_MARKS[s.mark].tone">
            <CodiconIcon :name="STEP_MARKS[s.mark].icon" :size="12" />
            <span class="sr-only" data-testid="ade-step-rail-state">{{
              t(STEP_MARKS[s.mark].label)
            }}</span>
          </span>
          <span :class="rowMeta">{{ pathOf(i) }}</span>
          <span
            class="line-clamp-2 text-kira-md break-words"
            :class="nameTone(s)"
            data-testid="ade-step-rail-name"
            >{{
              s.name
            }}</span
          >
          <TextTooltip v-if="s.reason" :text="s.reason">
            <span
              class="col-start-3 line-clamp-1 text-kira-sm break-words"
              :class="s.mark === 'failed' ? 'text-error' : 'text-muted-foreground'"
              >{{
                s.reason
              }}</span
            >
          </TextTooltip>
        </div>
      </li>
    </ol>
  </div>
</template>
