<script setup lang="ts">
import { useMutation } from '@tanstack/vue-query';
import CodiconIcon from '@theme/CodiconIcon.vue';
import CodeBlock from '@theme/components/CodeBlock.vue';
import DetailHeader from '@theme/components/DetailHeader.vue';
import Disclosure from '@theme/components/Disclosure.vue';
import InlineState from '@theme/components/InlineState.vue';
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { Button } from '@theme/components/ui/button';
import { t } from '@theme/i18n';
import { useAgentInfoFor } from '@workbench/agent/agentInfo';
import { useClaimPrompt } from '@workbench/prompts/promptsQueries';
import { computed, onMounted } from 'vue';
import { useAsyncAction } from '../../behaviour/asyncAction';
import { useAutomationsModule } from '../module';
import { useRerun } from '../runScript';
import SmartBadge from '../smart/SmartBadge.vue';
import RunElapsed from './RunElapsed.vue';
import RunLog from './RunLog.vue';
import RunOutcomeBlock from './RunOutcomeBlock.vue';
import RunStatusBadge from './RunStatusBadge.vue';
import { useScriptRun, useSeenRuns, useStopScriptRun } from './runsQueries';

// The tab of one smart script run: status, result, prompt sent, live log.
const props = defineProps<{ tab: { id: string; state: { runId: string; label?: string } } }>();
const ctx = useAutomationsModule();
const { run, query } = useScriptRun(() => props.tab.state.runId);
const stop = useStopScriptRun();
const decline = useMutation({
  mutationKey: ['scriptRuns', 'decline'],
  mutationFn: (id: string) => ctx.runs.confirmDecline(id),
});
const rerunRun = useRerun();
const { markSeen } = useSeenRuns();
onMounted(() => markSeen(props.tab.state.runId));

const { info: runAgent } = useAgentInfoFor(() => run.value?.provider ?? '');
const claim = useClaimPrompt();
const isSmart = computed(() => run.value?.kind === 'smart');
const live = computed(() => run.value?.state === 'running' || run.value?.state === 'waiting');
const ended = computed(() => run.value !== null && !live.value);
const canContinue = computed(
  () =>
    run.value !== null &&
    run.value.sessionId !== '' &&
    (run.value.state === 'blocked' || run.value.state === 'failed'),
);

const continueAction = useAsyncAction(async () => {
  const r = run.value;
  if (!r) return;
  const { command, token } = await ctx.runs.resumeCommand(r.id);
  await ctx.openTerminalTab({
    cwd: r.cwd,
    launch: {
      command,
      label: runAgent.value.productLabel,
      color: 'none',
      kind: 'agent',
      launchToken: token,
    },
  });
});

const rerun = useAsyncAction(async () => {
  if (run.value) await rerunRun(run.value);
});
</script>

<template>
  <!-- h-full: MainView's host is not a flex column, flex-1 alone takes content height. -->
  <div class="flex h-full min-h-0 flex-col" data-testid="script-run-view">
    <div v-if="!run" class="p-3">
      <InlineState
        :kind="query.isPending.value ? 'loading' : 'empty'"
        data-testid="script-run-missing"
      >
        {{
          query.isPending.value
            ? t('common.state.loading.loading')
            : t('automations.run.missing.emptyHint')
        }}
      </InlineState>
    </div>
    <template v-else>
      <DetailHeader :title="run.scriptName" data-testid="script-run-header">
        <template v-if="isSmart" #leading><SmartBadge /></template>
        <template #meta>
          <RunStatusBadge :state="run.state" />
          <RunElapsed :run="run" />
          <span v-if="isSmart" class="font-data">{{ run.model }}</span>
          <span v-if="run.resumedFrom" data-testid="script-run-resumed-from">{{
            t('automations.run.resumedFrom.label')
          }}</span>
        </template>
        <template v-if="run.state === 'waiting' || run.state === 'running'" #actions>
          <Button
            v-if="run.state === 'waiting'"
            variant="dialog-primary"
            size="kira"
            data-testid="run-review"
            @click="claim.mutate(`schedule:${run.id}`)"
          >
            {{ t('automations.run.review.label') }}
          </Button>
          <Button
            v-if="run.state === 'waiting'"
            variant="dialog"
            size="kira"
            data-testid="run-decline"
            @click="decline.mutate(run.id)"
          >
            {{ t('automations.run.decline.label') }}
          </Button>
          <Button
            v-if="run.state === 'running'"
            variant="toolbar"
            size="kira"
            data-testid="run-stop"
            @click="stop.mutate(run.id)"
            ><CodiconIcon name="debug-stop" :size="13" />{{ t('common.action.stop.label') }}
          </Button>
        </template>
      </DetailHeader>
      <div class="flex min-h-0 flex-1 flex-col gap-2 overflow-y-auto px-3 pb-3">
        <div v-if="ended" class="flex flex-col gap-1.5" data-testid="script-run-result">
          <RunOutcomeBlock :run="run" @rerun="rerun.run()" />
          <Button
            v-if="canContinue"
            variant="dialog"
            size="kira"
            class="self-start"
            data-testid="run-continue"
            @click="continueAction.run()"
          >
            {{ t('automations.run.continue.label') }}
          </Button>
          <Alert v-if="continueAction.error.value" variant="error"
            ><AlertDescription>{{ continueAction.error.value }}</AlertDescription></Alert
          >
          <Alert v-if="rerun.error.value" variant="error"
            ><AlertDescription>{{ rerun.error.value }}</AlertDescription></Alert
          >
        </div>
        <CodeBlock v-if="!isSmart" data-testid="script-run-command">{{ run.command }}</CodeBlock>
        <Disclosure
          v-if="isSmart"
          :label="t('automations.run.promptSent.label')"
          meta
          data-testid="script-run-prompt"
        >
          <CodeBlock>{{ run.prompt }}</CodeBlock>
        </Disclosure>
        <RunLog v-if="run.state !== 'waiting' && run.state !== 'skipped'" :run-id="run.id" />
      </div>
    </template>
  </div>
</template>
