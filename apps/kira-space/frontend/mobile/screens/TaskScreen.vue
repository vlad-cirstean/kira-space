<script setup lang="ts">
import AdeActivityIcon from '@ade/AdeActivityIcon.vue';
import { activityKind, activityLabel } from '@ade/activity';
import AdeTaskSteps from '@ade/details/AdeTaskSteps.vue';
import { toolLabel } from '@ade/details/timelineLine';
import AdeBranchFoldToggle from '@ade/plan/AdeBranchFoldToggle.vue';
import AdeLastSaid from '@ade/sessions/AdeLastSaid.vue';
import AdeSessionHead from '@ade/sessions/AdeSessionHead.vue';
import { sessionAgoAt } from '@ade/sessions/sessionView';
import CodiconIcon from '@theme/CodiconIcon.vue';
import DetailHeader from '@theme/components/DetailHeader.vue';
import EmptyState from '@theme/components/EmptyState.vue';
import SectionHeading from '@theme/components/SectionHeading.vue';
import { Alert } from '@theme/components/ui/alert';
import { Button } from '@theme/components/ui/button';
import { formatRelative } from '@theme/format';
import { t } from '@theme/i18n';
import { rowMeta } from '@theme/lib/rowVariants';
import ColourBand from '@workbench/components/ColourBand.vue';
import QueryState from '@workbench/components/QueryState.vue';
import { storeToRefs } from 'pinia';
import { computed, ref, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import PermissionHint from '../components/PermissionHint.vue';
import PhoneBranchRow from '../components/PhoneBranchRow.vue';
import PhoneKiraAsks from '../components/PhoneKiraAsks.vue';
import PhoneNeedsButtons from '../components/PhoneNeedsButtons.vue';
import PhoneNeedsPrompts from '../components/PhoneNeedsPrompts.vue';
import PhoneOrchestratorStart from '../components/PhoneOrchestratorStart.vue';
import PhoneRunRow from '../components/PhoneRunRow.vue';
import PhoneTaskActions from '../components/PhoneTaskActions.vue';
import PhoneTaskChips from '../components/PhoneTaskChips.vue';
import PhoneTaskFacts from '../components/PhoneTaskFacts.vue';
import PhoneTaskRow from '../components/PhoneTaskRow.vue';
import PhoneTimeline from '../components/PhoneTimeline.vue';
import { useAuthStore } from '../state/auth';
import { useNeedsActions } from '../state/useNeedsActions';
import { usePhoneBoard } from '../state/usePhoneBoard';
import { usePhoneRuns } from '../state/usePhoneStatus';

// One task, all of it on one scrolling page. Main sections first, as on the desktop Main tab; then
// Activity: notes and task events, as on the desktop Activity tab.
const route = useRoute();
const router = useRouter();
const { model, boardQuery, nowMs } = usePhoneBoard();
const { permissions } = storeToRefs(useAuthStore());
const needsActions = useNeedsActions();
const runsQuery = usePhoneRuns();

const taskId = computed(() => String(route.params.taskId ?? ''));
const card = computed(() => model.value?.cards.get(taskId.value) ?? null);
const parent = computed(() => {
  const id = card.value?.task.parentId;
  const title = id ? model.value?.cards.get(id)?.title : undefined;
  return id && title ? { id, title } : null;
});
const subtasks = computed(() =>
  [...(model.value?.cards.values() ?? [])].filter((c) => c.task.parentId === taskId.value),
);
const needs = computed(() => model.value?.needs.filter((n) => n.taskId === taskId.value) ?? []);
const needsAgentInput = computed(
  () =>
    !permissions.value.agentInput && needs.value.some((n) => n.sessionId && n.kind === 'question'),
);
const issueKey = computed(() =>
  card.value?.jira && card.value.jira !== card.value.title ? card.value.jira : '',
);
const hostUrl = computed(() => {
  const url = card.value?.task.hostUrl ?? '';
  return /^https?:\/\//i.test(url) ? url : '';
});
const taskRuns = computed(() =>
  (runsQuery.data.value ?? []).filter((r) => r.taskId === taskId.value),
);
const notes = computed(() => card.value?.task.notes ?? '');
const foldOpen = ref(false);
watch(taskId, () => {
  foldOpen.value = false;
});

function back(): void {
  if (window.history.state?.back) router.back();
  else void router.push('/plan');
}
</script>

<template>
  <section class="flex flex-col" data-testid="task-screen">
    <QueryState :query="boardQuery" :is-empty="() => false">
      <template #error>
        <Alert variant="error" strip data-testid="task-error">{{
          t('mobile.task.loadError.error')
        }}</Alert>
      </template>
      <EmptyState
        v-if="model && !card"
        fill
        icon="tasklist"
        data-testid="task-gone"
        :title="t('mobile.task.gone.title')"
        :description="t('mobile.task.gone.body')"
      >
        <Button size="touch" as-child variant="dialog" class="no-underline">
          <RouterLink to="/plan">{{ t('mobile.task.gone.link.label') }}</RouterLink>
        </Button>
      </EmptyState>
      <template v-else-if="card && model">
        <ColourBand :hue="card.hue">
          <header
            class="flex items-start gap-2 border-b border-border px-3 py-3"
            data-testid="task-head"
          >
            <Button
              size="touch"
              variant="dialog"
              :aria-label="t('common.action.back.label')"
              data-testid="task-back"
              @click="back"
            >
              <CodiconIcon name="arrow-left" :size="16" />
            </Button>
            <DetailHeader
              flush
              wrap
              :title="card.title"
              title-testid="task-title"
              class="min-w-0 flex-1"
            >
              <span class="flex flex-wrap items-center gap-1.5 text-kira-sm">
                <PhoneTaskChips :task="card" />
                <span v-if="issueKey" class="font-data text-subtle" data-testid="task-issue">{{
                  issueKey
                }}</span>
                <a
                  v-if="hostUrl"
                  :href="hostUrl"
                  target="_blank"
                  rel="noopener noreferrer"
                  data-testid="task-host-link"
                  >{{
                    t('common.action.open.label')
                  }}</a
                >
              </span>
              <PhoneOrchestratorStart :task="card" />
            </DetailHeader>
          </header>
        </ColourBand>

        <AdeTaskSteps :task-id="taskId" class="px-3 py-2" />
        <PhoneTaskFacts :task="card" :parent="parent" />
        <PhoneTaskActions :task="card" />

        <template v-if="needs.length">
          <div class="px-1.5 pt-3"><SectionHeading :label="t('common.needsYou.status')" /></div>
          <PermissionHint v-if="needsAgentInput" :what="t('mobile.needs.replyOff.hint')" />
          <div
            v-for="item in needs"
            :key="item.id"
            class="flex flex-col gap-1 border-b border-border px-3 py-3"
            data-testid="task-needs"
            :data-kind="item.kind"
          >
            <span class="text-kira-md text-warn">{{ item.what }}</span>
            <span v-if="item.detail" class="text-kira-sm text-muted-foreground">{{
              item.detail
            }}</span>
            <PhoneNeedsButtons
              v-if="
                item.kind === 'sandbox blocked' || item.kind === 'worktree unattached'
                  ? permissions.write
                  : permissions.agentInput && item.sessionId
              "
              :kind="item.kind"
              :session-id="item.sessionId"
              :task-id="item.taskId"
              :worktree="item.worktree"
              @reply="
                needsActions.replying.value = { sessionId: item.sessionId, context: item.what }
              "
            />
          </div>
          <PhoneNeedsPrompts :actions="needsActions" />
        </template>

        <PhoneKiraAsks :task-id="taskId" />

        <template v-if="card.sessionViews.length">
          <div class="px-1.5 pt-3"
            ><SectionHeading :label="t('space.common.sessions.label')" /></div
          >
          <ul class="m-0 flex list-none flex-col gap-1 px-3 py-2" data-testid="plan-session-list">
            <li
              v-for="view in card.sessionViews"
              :key="view.session.id"
              class="flex items-center gap-2 text-kira-sm"
              data-testid="plan-session"
              :data-kind="view.kind"
            >
              <span class="flex min-w-0 flex-1 flex-col">
                <AdeSessionHead
                  :kind="view.kind"
                  :name="view.tabName"
                  :ago="formatRelative(sessionAgoAt(view.session), nowMs)"
                  ><span class="shrink-0" :class="rowMeta">{{
                    activityLabel(view.kind)
                  }}</span></AdeSessionHead
                >
                <span
                  v-if="view.session.status"
                  class="truncate"
                  data-testid="plan-session-status"
                  >{{
                    view.session.waitingOn
                      ? t('common.dotPair.label', {
                          first: view.session.status,
                          second: t('space.ade.status.waitingOnWhat.label', {
                            what: view.session.waitingOn,
                          }),
                        })
                      : view.session.status
                  }}</span
                >
                <span
                  v-if="view.session.lastTool"
                  class="truncate text-muted-foreground"
                  data-testid="plan-session-last-tool"
                  >{{
                    t('space.ade.sessionList.lastTool.label', {
                      tool: toolLabel(view.session.lastTool),
                    })
                  }}</span
                >
                <AdeLastSaid :session="view.session" empty testid="plan-session-last-said" />
              </span>
              <Button
                v-if="
                  permissions.agentInput &&
                  view.session.mode === 'tui' &&
                  view.session.state === 'running'
                "
                size="touch"
                as-child
                variant="dialog"
                class="no-underline"
              >
                <RouterLink
                  :to="{ name: 'terminal', params: { sessionId: view.session.id } }"
                  class="inline-flex items-center gap-2"
                  data-testid="plan-terminal"
                  :data-activity="activityKind(view.session)"
                >
                  <AdeActivityIcon :kind="activityKind(view.session)" bare />
                  {{ t('common.module.terminal.label') }}</RouterLink
                >
              </Button>
            </li>
          </ul>
        </template>

        <template v-if="card.branches.length">
          <div class="px-1.5 pt-3"
            ><SectionHeading :label="t('common.module.branches.label')" /></div
          >
          <ul class="m-0 flex list-none flex-col gap-2 px-3 py-2" data-testid="plan-branches">
            <PhoneBranchRow
              v-for="branch in foldOpen ? card.branches : card.foldBranches"
              :key="branch.id"
              :branch="branch"
            />
          </ul>
          <AdeBranchFoldToggle
            v-if="card.foldHidden > 0"
            :hidden="card.foldHidden"
            :open="foldOpen"
            class="mx-3 min-h-touch"
            @toggle="foldOpen = !foldOpen"
          />
        </template>

        <template v-if="subtasks.length">
          <div class="px-1.5 pt-3"><SectionHeading :label="t('mobile.task.children.title')" /></div>
          <ul class="m-0 flex list-none flex-col gap-2 px-3 py-2" data-testid="task-children">
            <PhoneTaskRow
              v-for="child in subtasks"
              :key="child.task.id"
              :task="child"
              :now-ms="nowMs"
            />
          </ul>
        </template>

        <template v-if="taskRuns.length">
          <div class="px-1.5 pt-3"><SectionHeading :label="t('common.scriptRuns.label')" /></div>
          <ul class="m-0 flex list-none flex-col p-0" data-testid="plan-runs">
            <PhoneRunRow v-for="run in taskRuns" :key="run.id" :run="run" />
          </ul>
        </template>

        <section class="flex flex-col" data-testid="task-activity">
          <div class="px-1.5 pt-3"
            ><SectionHeading
              :label="t('common.activity.label')"
              data-testid="task-activity-title"
            /></div
          >
          <p
            class="m-0 whitespace-pre-wrap px-3 py-2 text-kira-md"
            :class="notes ? 'text-fg' : 'text-subtle'"
            data-testid="task-notes"
            >{{
              notes || t('mobile.task.notes.empty')
            }}</p
          >

          <PhoneTimeline :task-id="taskId" />
        </section>
      </template>
    </QueryState>
  </section>
</template>
