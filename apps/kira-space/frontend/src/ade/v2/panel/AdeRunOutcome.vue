<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { Badge } from '@theme/components/ui/badge';
import { Button } from '@theme/components/ui/button';
import { Card } from '@theme/components/ui/card';
import { FieldDescription } from '@theme/components/ui/field';
import { t } from '@theme/i18n';
import { ICON } from '@theme/icons';
import { type StatusTone, TONE_BADGE } from '@theme/lib/statusTone';
import { useCopy } from '@workbench/behaviour/clipboard';
import { computed, ref } from 'vue';
import { runStateLabel } from '../runState';
import type { Run } from '../wire';
import AdeRunLog from './AdeRunLog.vue';
import AdeRunSandboxBadge from './AdeRunSandboxBadge.vue';
import { outcomeText } from './outcomeText';

// The outcome of a step run.
const props = defineProps<{
  run: Run;
  title: string;
}>();

const { copy: copyText, copied, error: copyError } = useCopy();
const showLog = ref(false);
const outcome = computed(() => props.run.outcome);
const STATE_TONE: Record<string, StatusTone> = {
  done: 'ok',
  failed: 'error',
  stuck: 'error',
  back: 'warn',
  running: 'info',
  pending: 'neutral',
  review: 'info',
};
const state = computed(() => runStateLabel(props.run.state));

// A step's own result, shown next to the state; implicit done and failed add nothing.
const result = computed(() => {
  const id = outcome.value?.result ?? '';
  return id && id !== 'done' && id !== 'failed' ? id : '';
});
const resultTone = computed<StatusTone>(() => (outcome.value?.status === 'done' ? 'ok' : 'error'));
const route = computed(() => {
  const r = outcome.value?.route ?? '';
  switch (r) {
    case '':
    case 'next':
      return '';
    case 'end':
      return t('space.ade.outcome.routeEnd.label');
    case 'stop':
      return t('space.ade.activity.stopped.status');
    case 'retry':
      return `↻ ${props.run.note}`;
    default:
      return r.startsWith('back:') ? `↩ ${props.run.note}` : `→ ${r}`;
  }
});

const endedBy = computed(() => {
  const o = outcome.value;
  if (!o) return '';
  return [
    t(o.reported ? 'space.ade.outcome.endedByReported.label' : 'space.ade.outcome.endedBy.label', {
      source: o.source,
    }),
  ].join(' · ');
});

function copy(): void {
  void copyText(outcomeText(props.run, props.title, state.value));
}
</script>

<template>
  <Card data-testid="ade-run-outcome" :data-run-id="run.id">
    <div class="flex items-center gap-2">
      <span class="text-kira-sm text-muted-foreground">{{ title }}</span>
      <Badge :variant="TONE_BADGE[STATE_TONE[run.state] ?? 'neutral']">{{ state }}</Badge>
      <span v-if="result" data-testid="ade-outcome-result"
        ><Badge :variant="TONE_BADGE[resultTone]">{{ result }}</Badge></span
      >
      <span
        v-if="route"
        class="text-kira-sm text-muted-foreground"
        data-testid="ade-outcome-route"
        >{{
          route
        }}</span
      >
      <AdeRunSandboxBadge
        v-if="run.sandbox && run.sandbox.denials > 0"
        :run-id="run.id"
        :badge="run.sandbox"
      />
      <span class="flex-1" />
      <Button variant="toolbar" size="kira" data-testid="ade-outcome-copy" @click="copy"
        ><CodiconIcon :name="ICON.copy" :size="13" />
        {{ copied ? t('common.copy.copied.announce') : t('common.copyForAgent.label') }}
      </Button>
    </div>
    <p v-if="outcome?.reason" class="m-0 text-kira-md" data-testid="ade-outcome-reason">{{
      outcome.reason
    }}</p>
    <FieldDescription v-if="outcome" data-testid="ade-outcome-source">{{
      endedBy
    }}</FieldDescription>
    <Alert v-if="copyError" variant="error"
      ><AlertDescription>{{ copyError }}</AlertDescription></Alert
    >
    <Button
      variant="toolbar"
      size="kira"
      class="self-start"
      data-testid="ade-outcome-log-toggle"
      @click="showLog = !showLog"
      ><CodiconIcon name="output" :size="13" />
      {{ showLog ? t('space.common.hideLog.label') : t('space.common.showLog.label') }}
    </Button>
    <AdeRunLog v-if="showLog" kind="run" :id="run.id" />
  </Card>
</template>
