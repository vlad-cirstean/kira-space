<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { Button } from '@theme/components/ui/button';
import { FieldDescription } from '@theme/components/ui/field';
import { t } from '@theme/i18n';
import { useAgentInfo } from '@workbench/agent/agentInfo';
import { useTaskAction } from '@workbench/behaviour/asyncAction';
import { computed, ref } from 'vue';
import { useTerminalsStore } from '../../../state/terminals';
import { useAgentSessionsStore } from '../../state';
import { withTuiActivity } from '../activity';
import { blockingSetups } from '../board/setupGate';
import { useLaunchOpener } from '../dialog/useLaunchOpener';
import AdeSetupProgress from '../panel/AdeSetupProgress.vue';
import { useBoard, useFocusSession, useLaunchReviewAgent, useReviewAgent } from '../queries';
import AdeTuiPane from '../sessions/AdeTuiPane.vue';
import { type SessionLookup, sessionView } from '../sessions/sessionView';
import { useServicesGate } from '../state/useServicesGate';
import { isPreparing, useSetupWait } from '../state/useSetupWait';
import type { ReviewWindowTarget } from '../wire';
import AdeReviewSendBar from './AdeReviewSendBar.vue';
import { useReviewComments } from './useReviewComments';

// One process per task, never two.
const props = defineProps<{ target: ReviewWindowTarget; repoLabel: string }>();

const terminals = useTerminalsStore();
const launchOpener = useLaunchOpener();
const agentStore = useAgentSessionsStore();
const agent = useReviewAgent(() => props.target.taskId);
const launchM = useLaunchReviewAgent();
const focusM = useFocusSession();
const comments = useReviewComments(() => props.target);

const board = useBoard();
// The review worktree may still be preparing: Start waits rather than fails.
const setups = computed(() =>
  blockingSetups(board.data.value, props.target.taskId, [props.target.branchId]),
);
const setupWait = useSetupWait(() => start());
const waitingSetup = setupWait.waiting;

const note = ref('');
const surface = useTaskAction();
const { ensureServices } = useServicesGate();
const error = surface.error;
const missing = ref(false);

const session = computed(() => {
  const s = agent.data.value?.session;
  return s ? (withTuiActivity([s], agentStore.activity)[0] ?? null) : null;
});
const running = computed(() => session.value?.state === 'running');
const here = computed(
  () => running.value && terminals.terminalSession(session.value?.terminalId ?? '') !== undefined,
);

const openCount = computed(
  () => (comments.query.data.value ?? []).filter((c) => c.state === 'open').length,
);
const { info: agentInfo } = useAgentInfo();
const lookup = computed<SessionLookup>(() => ({
  task: () => undefined,
  branch: () => undefined,
  repoLabel: () => '',
  workflow: () => undefined,
  headlessLabel: agentInfo.value.headlessLabel,
}));
const view = computed(() => (session.value ? sessionView(session.value, lookup.value) : null));

async function start(): Promise<void> {
  note.value = '';
  await surface.run(async () => {
    try {
      const result = await launchM.mutateAsync({ taskId: props.target.taskId });
      setupWait.stop();
      note.value = result.note;
      await launchOpener.open(result.launch);
    } catch (err) {
      if (isPreparing(err)) {
        setupWait.start();
      } else {
        setupWait.stop();
        throw err;
      }
    } finally {
      await agent.refetch();
    }
  });
}

async function begin(): Promise<void> {
  let go = false;
  await surface.run(async () => {
    go = await ensureServices(props.target.taskId);
  });
  if (go) await start();
}

async function focus(): Promise<void> {
  if (!session.value) return;
  missing.value = false;
  const shown = await focusM
    .mutateAsync({ sessionId: session.value.id, taskId: props.target.taskId })
    .catch(() => false);
  if (!shown) missing.value = true;
}
</script>

<template>
  <div class="flex h-full min-h-0 flex-col" data-testid="ade-review-agent">
    <Alert v-if="note" variant="info" strip data-testid="ade-review-note">
      <AlertDescription>{{ note }}</AlertDescription>
    </Alert>
    <AdeReviewSendBar :target="target" :open-count="openCount" @sent="comments.refresh()" />
    <template v-if="session && running && view">
      <AdeTuiPane v-if="here" :view="view" class="min-h-0 flex-1" />
      <div
        v-else
        class="flex flex-col items-start gap-2 p-3 text-kira-md"
        data-testid="ade-review-elsewhere"
      >
        <p class="m-0">{{ t('space.ade.review.agent.elsewhere.hint') }}</p>
        <Button variant="toolbar" size="kira" data-testid="ade-review-focus" @click="focus"
          ><CodiconIcon name="go-to-file" :size="13" />
          {{ t('space.ade.review.agent.focus.label') }}</Button
        >
        <FieldDescription v-if="missing">{{
          t('space.ade.review.agent.gone.hint')
        }}</FieldDescription>
      </div>
    </template>
    <div
      v-else
      class="flex flex-col items-start gap-2 p-3 text-kira-md"
      data-testid="ade-review-start-box"
    >
      <FieldDescription>{{ t('space.ade.review.agent.intro.hint') }}</FieldDescription>
      <AdeSetupProgress
        v-for="b in setups"
        :key="b.id"
        class="w-full"
        :branch="b"
        :repo="repoLabel"
        data-testid="ade-review-setup"
      />
      <Button
        variant="toolbar"
        size="kira"
        :pending="launchM.isPending.value"
        :disabled="waitingSetup"
        data-testid="ade-review-start"
        @click="begin"
        ><CodiconIcon name="play" :size="13" />
        {{
          waitingSetup
            ? t('space.ade.agentDialog.startsWhenReady.loading')
            : session
              ? t('space.ade.review.agent.resume.label')
              : t('space.ade.review.agent.start.label')
        }}
      </Button>
    </div>
    <div v-if="error" class="px-3 pb-2">
      <Alert variant="error" data-testid="ade-review-start-error"
        ><AlertDescription>{{ error }}</AlertDescription></Alert
      >
    </div>
  </div>
</template>
