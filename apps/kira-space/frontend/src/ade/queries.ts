import type { QueryClient } from '@tanstack/vue-query';
import { useDebounceFn } from '@vueuse/core';
import { TIMING } from '@workbench/behaviour/timing';
import { watch } from 'vue';
import { control } from '../bridge/control';
import { repoConfigKey } from '../repo/state/repoConfigQueries';
import { reposKey } from '../repo/state/reposQueries';
import { control as studioControl } from '../studio/bridge/control';
import type { useAgentSessionsStore } from './state';
import { invalidateTaskFamily } from './v2/boardEvent';
import { agentContextKey } from './v2/context/queries';
import { installMobileLaunch } from './v2/dialog/mobileLaunch';
import { adeTurns } from './v2/dialog/turnWatch';
import {
  artifactsPrefix,
  dbAuditPrefix,
  diskPrefix,
  handoversPrefix,
  playbookTextKey,
  proofsPrefix,
  reviewStepPrefix,
  stepYamlKey,
  workflowYamlKey,
} from './v2/queries';
import { installAdeReadSignals } from './v2/readSignals';
import { agentSettingsKey } from './v2/settings/queries';
import { useAdeBoardUiStore } from './v2/state/adeBoardUi';
import { trackedUpdatesKey } from './v2/updates/queries';

const reviewAgentPrefix = ['adetask', 'reviewAgent'] as const;

/** Called once from `main.ts`, no teardown: wires session, agent-hook, repos, workflows and
 * sessions pushes beyond the shared read upkeep. */
export function installAdeSignals(
  queryClient: QueryClient,
  agent: Pick<ReturnType<typeof useAgentSessionsStore>, 'sessions'>,
): void {
  // A launch not yet listed among live terminals is not `ended`; once per window, so a review
  // window's watch also resolves.
  watch(
    () => agent.sessions.map((s) => s.terminalId),
    (ids) => adeTurns.onLive(ids),
    { immediate: true },
  );
  installAdeReadSignals(queryClient, {
    onBoard: control.onAdeTaskBoard,
    onWorkflows: control.onAdeTaskWorkflows,
    onSessions: control.onAdeTaskSessions,
    onRuns: control.onAdeTaskRuns,
    onLog: control.onAdeTaskLog,
  });
  control.onAdeTaskRepos(() => {
    void queryClient.invalidateQueries({ queryKey: reposKey, exact: true });
  });
  // Desktop-only extras on top of the shared read upkeep.
  control.onAdeTaskWorkflows(() => {
    void queryClient.invalidateQueries({ queryKey: workflowYamlKey });
    void queryClient.invalidateQueries({ queryKey: playbookTextKey });
    void queryClient.invalidateQueries({ queryKey: stepYamlKey });
  });
  control.onAdeTaskSessions(() => {
    void queryClient.invalidateQueries({ queryKey: reviewAgentPrefix });
  });
  control.onRepoConfigChanged(() => {
    void queryClient.invalidateQueries({ queryKey: repoConfigKey });
    void queryClient.invalidateQueries({ queryKey: reposKey, exact: true });
  });
  control.onAgentContextChanged(() => {
    void queryClient.invalidateQueries({ queryKey: agentContextKey });
  });
  control.onAgentSettingsChanged(() => {
    void queryClient.invalidateQueries({ queryKey: agentSettingsKey });
  });
  // Review steps are keyed by task: a push refetches only the tasks it names. A comment write
  // names no task and changes nothing a step shows.
  control.onAdeTaskReview((event) => {
    if (event.taskId) {
      void queryClient.invalidateQueries({ queryKey: [...reviewStepPrefix, event.taskId] });
    }
  });
  control.onAdeTaskBoard((change) => {
    invalidateTaskFamily(queryClient, reviewStepPrefix, change);
    invalidateTaskFamily(queryClient, handoversPrefix, change);
    invalidateTaskFamily(queryClient, artifactsPrefix, change);
    invalidateTaskFamily(queryClient, diskPrefix, change);
    invalidateTaskFamily(queryClient, proofsPrefix, change);
  });
  // A proof session closing, attaching or deleting changes a task's chain.
  studioControl.onProofChanged(() => {
    void queryClient.invalidateQueries({ queryKey: proofsPrefix });
  });
  // A burst of Studio calls refetches the trail once.
  const dbAuditTasks = new Set<string>();
  const refreshDbAudit = useDebounceFn(() => {
    for (const taskId of dbAuditTasks) {
      void queryClient.invalidateQueries({ queryKey: [...dbAuditPrefix, taskId] });
    }
    dbAuditTasks.clear();
  }, TIMING.search);
  control.onAdeTaskDbAudit((event) => {
    dbAuditTasks.add(event.taskId);
    void refreshDbAudit();
  });
  control.onAdeTaskRuns((event) => {
    for (const taskId of new Set(event.runs.map((r) => r.taskId))) {
      void queryClient.invalidateQueries({ queryKey: [...reviewStepPrefix, taskId] });
    }
  });
  control.onAdeTaskUpdates(() => {
    void queryClient.invalidateQueries({ queryKey: trackedUpdatesKey, exact: true });
  });
  control.onAdeTaskOpenSession((event) => {
    useAdeBoardUiStore().openSession(event);
  });
  control.onAgentEvent((event) => adeTurns.onEvent(event));
  installMobileLaunch();
}
