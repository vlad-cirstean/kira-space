<script setup lang="ts">
import { t } from '@theme/i18n';
import { computed } from 'vue';
import { useRepos } from '../../../repo/state/reposQueries';
import AdeOrchestratorStart from '../AdeOrchestratorStart.vue';
import { useBoard, useSessions } from '../queries';
import AdeTuiPane from '../sessions/AdeTuiPane.vue';
import { type SessionLookup, sessionView } from '../sessions/sessionView';
import { useAgentStart } from '../sessions/useAgentStart';
import type { ReviewWindowTarget } from '../wire';
import { runningOrchestrator, useAgentReturn } from './agentHandoff';

// The task's orchestrator: its terminal moves here with the window and back on close; off, a
// Start button.
const props = defineProps<{ target: ReviewWindowTarget }>();

const board = useBoard();
const repos = useRepos();
const sessions = useSessions();
const agentStart = useAgentStart();

const task = computed(() => board.data.value?.tasks.find((x) => x.id === props.target.taskId));
const lookup = computed<SessionLookup>(() => ({
  task: (id) => board.data.value?.tasks.find((x) => x.id === id),
  branch: (id) => board.data.value?.branches.find((b) => b.id === id),
  repoLabel: (codeRepoId) => {
    const r = repos.data.value?.repos.find((x) => x.codeRepoId === codeRepoId);
    return r ? r.nickname || r.name : codeRepoId;
  },
}));
const running = computed(() =>
  runningOrchestrator(sessions.data.value?.sessions ?? [], props.target.taskId),
);
const view = computed(() => (running.value ? sessionView(running.value, lookup.value) : null));

useAgentReturn(() => running.value?.terminalId ?? '');
</script>

<template>
  <div class="flex h-full min-h-0 flex-col" data-testid="ade-review-agent">
    <AdeTuiPane v-if="view" :view="view" />
    <div v-else class="flex flex-1 flex-col items-center justify-center gap-3 p-4 text-center">
      <p class="m-0 text-kira-md text-muted-foreground" data-testid="ade-review-agent-off">
        {{ t('space.ade.review.agent.off.label') }}
      </p>
      <AdeOrchestratorStart v-if="task" :task="task" @start="agentStart.startTask(task.id)" />
    </div>
  </div>
</template>
