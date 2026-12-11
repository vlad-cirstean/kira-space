<script setup lang="ts">
import AdeRunLog from '@ade/panel/AdeRunLog.vue';
import { THEME_TONE } from '@ade/tones';
import { Badge } from '@theme/components/ui/badge';
import { Button } from '@theme/components/ui/button';
import { Collapsible, CollapsibleContent } from '@theme/components/ui/collapsible';
import { formatElapsed } from '@theme/format';
import { t } from '@theme/i18n';
import { TONE_TEXT } from '@theme/lib/statusTone';
import { computed, ref } from 'vue';
import type { PhoneTask } from '../state/usePhoneBoard';

// The Workflow block: one row per step, its run lines per repo, a failed run's reason, and the
// run's log on demand.
const props = defineProps<{ task: PhoneTask; nowMs: number }>();

const open = ref<ReadonlySet<string>>(new Set());
function toggle(runId: string): void {
  const next = new Set(open.value);
  if (!next.delete(runId)) next.add(runId);
  open.value = next;
}

const repoOf = computed(() => new Map(props.task.branches.map((b) => [b.id, b.repo])));
const STATE_LABEL = {
  past: 'common.done.status',
  now: 'common.now.status',
  next: 'common.action.next.label',
  skipped: 'common.skipped.status',
} as const;

function elapsed(runId: string): string {
  const run = props.task.task.runs.find((r) => r.id === runId);
  if (!run || run.startedAt === null) return '';
  const end = run.finishedAt ?? (run.state === 'running' ? props.nowMs : null);
  return end === null ? '' : formatElapsed(end - run.startedAt);
}
const bad = (state: string): boolean => state === 'failed' || state === 'stuck';
</script>

<template>
  <ol class="m-0 flex list-none flex-col p-0" data-testid="plan-steps">
    <li v-if="!task.blocks.length" class="px-3 py-2 text-kira-sm text-subtle">{{
      t('mobile.plan.noWorkflow.empty')
    }}</li>
    <li
      v-for="block in task.blocks"
      :key="block.step.id"
      class="flex flex-col gap-1 border-b border-border px-3 py-2"
      data-testid="task-step"
      :data-step-id="block.step.id"
      :data-state="block.state"
    >
      <span class="flex flex-wrap items-center gap-2 text-kira-md">
        <span class="text-subtle">{{ block.step.n }}.</span>
        <span
          class="min-w-0 font-medium"
          :class="block.state === 'past' ? 'text-muted-foreground' : 'text-fg'"
          >{{
            block.step.name
          }}</span
        >
        <Badge>{{ t(STATE_LABEL[block.state]) }}</Badge>
        <span class="text-kira-sm text-subtle">{{ block.mode }}</span>
      </span>
      <span class="flex flex-wrap items-center gap-x-2 text-kira-sm">
        <span :class="TONE_TEXT[THEME_TONE[block.tone]]" data-testid="task-step-status">{{
          block.statusText
        }}</span>
        <span v-if="block.gated" class="text-warn">{{
          t('space.ade.stepBlock.needsApproval.status')
        }}</span>
        <span v-if="block.routeText" class="text-info">{{ block.routeText }}</span>
        <span v-if="block.scope" class="min-w-0 truncate text-subtle">{{ block.scope }}</span>
      </span>
      <Collapsible v-for="rl in block.runs" :key="rl.run.branchId" :open="open.has(rl.run.runId)">
        <div
          class="flex flex-col gap-0.5 pl-4 text-kira-sm"
          data-testid="task-run-line"
          :data-state="rl.run.state"
        >
          <span class="flex flex-wrap items-center gap-x-2">
            <span :class="TONE_TEXT[THEME_TONE[rl.tone]]">{{ rl.glyph }}</span>
            <span class="text-fg">{{
              repoOf.get(rl.run.branchId) ?? t('space.ade.stepBlock.taskFolder.label')
            }}</span>
            <span :class="TONE_TEXT[THEME_TONE[rl.tone]]">{{ rl.status }}</span>
            <span v-if="rl.returns" class="text-warn">{{ rl.returns }}</span>
            <span v-if="elapsed(rl.run.runId)" class="text-subtle">{{
              elapsed(rl.run.runId)
            }}</span>
            <Button
              v-if="rl.hasLog"
              size="touch"
              variant="dialog"
              class="ml-auto"
              data-testid="task-run-log-toggle"
              @click="toggle(rl.run.runId)"
            >
              {{
                open.has(rl.run.runId)
                  ? t('space.common.hideLog.label')
                  : t('space.common.showLog.label')
              }}
            </Button>
          </span>
          <span
            v-if="rl.note"
            :class="bad(rl.run.state) ? 'text-error' : 'text-muted-foreground'"
            data-testid="task-run-note"
            >{{
              rl.note
            }}</span
          >
        </div>
        <CollapsibleContent class="pt-1 pl-4">
          <AdeRunLog kind="run" :id="rl.run.runId" max-height="50vh" />
        </CollapsibleContent>
      </Collapsible>
    </li>
  </ol>
</template>
