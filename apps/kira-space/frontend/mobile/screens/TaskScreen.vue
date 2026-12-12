<script setup lang="ts">
import AdeActivityIcon from '@ade/AdeActivityIcon.vue';
import { activityKind, activityLabel } from '@ade/activity';
import { statusWhy } from '@ade/board/panelFacts';
import AdeTaskSteps from '@ade/details/AdeTaskSteps.vue';
import CodiconIcon from '@theme/CodiconIcon.vue';
import { BAND, bandStyle } from '@theme/colour';
import DetailHeader from '@theme/components/DetailHeader.vue';
import EmptyState from '@theme/components/EmptyState.vue';
import SectionHeading from '@theme/components/SectionHeading.vue';
import { Alert } from '@theme/components/ui/alert';
import { Button } from '@theme/components/ui/button';
import { formatRelative } from '@theme/format';
import { t } from '@theme/i18n';
import { cn } from '@theme/lib/utils';
import QueryState from '@workbench/components/QueryState.vue';
import { storeToRefs } from 'pinia';
import { computed } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import PermissionHint from '../components/PermissionHint.vue';
import PhoneBranchRow from '../components/PhoneBranchRow.vue';
import PhoneKiraAsks from '../components/PhoneKiraAsks.vue';
import PhoneNeedsButtons from '../components/PhoneNeedsButtons.vue';
import PhoneNeedsPrompts from '../components/PhoneNeedsPrompts.vue';
import PhoneRunRow from '../components/PhoneRunRow.vue';
import PhoneStepList from '../components/PhoneStepList.vue';
import PhoneTaskActions from '../components/PhoneTaskActions.vue';
import PhoneTaskChips from '../components/PhoneTaskChips.vue';
import PhoneTaskFacts from '../components/PhoneTaskFacts.vue';
import PhoneTaskRow from '../components/PhoneTaskRow.vue';
import PhoneTimeline from '../components/PhoneTimeline.vue';
import { useAuthStore } from '../state/auth';
import { useNeedsActions } from '../state/useNeedsActions';
import { usePhoneBoard } from '../state/usePhoneBoard';
import { usePhoneRuns } from '../state/usePhoneStatus';

// One task, all of it on one scrolling page: rail first, as on the desktop Main tab; task events
// after notes, as in Details.
const route = useRoute();
const router = useRouter();
const { model, boardQuery, nowMs } = usePhoneBoard();
const { permissions } = storeToRefs(useAuthStore());
const needsActions = useNeedsActions();
const runsQuery = usePhoneRuns();

const taskId = computed(() => String(route.params.taskId ?? ''));
const card = computed(() => model.value?.cards.get(taskId.value) ?? null);
const why = computed(() =>
  card.value ? statusWhy(card.value.task, card.value.blocked, card.value.progress) : '',
);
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
    !permissions.value.agentInput &&
    needs.value.some((n) => n.sessionId && (n.kind === 'question' || n.kind === 'stuck run')),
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
const statuses = computed(() => boardQuery.data.value?.statuses ?? []);
const handover = computed(() => card.value?.task.handoverIn ?? null);
const notes = computed(() => card.value?.task.notes ?? '');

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
        <header
          :class="cn('flex items-start gap-2 border-b border-border px-3 py-3', BAND)"
          :style="bandStyle(card.hue)"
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
          </DetailHeader>
        </header>

        <AdeTaskSteps :task-id="taskId" class="px-3 py-2" />
        <PhoneTaskFacts :task="card" :why="why" :parent="parent" />
        <PhoneTaskActions :task="card" :statuses="statuses" />

        <template v-if="needs.length">
          <SectionHeading :label="t('common.needsYou.status')" />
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
              v-if="permissions.agentInput && item.sessionId"
              :kind="item.kind"
              :session-id="item.sessionId"
              @reply="
                needsActions.replying.value = { sessionId: item.sessionId, context: item.what }
              "
              @take-over="needsActions.askTakeOver(item.sessionId, item.what)"
            />
          </div>
          <PhoneNeedsPrompts :actions="needsActions" />
        </template>

        <PhoneKiraAsks :task-id="taskId" />

        <template v-if="handover">
          <SectionHeading :label="t('mobile.task.handover.title')" />
          <div class="flex flex-col gap-1 px-3 py-2" data-testid="task-handover">
            <span class="text-kira-sm text-subtle">{{
              t('mobile.task.handoverFrom.label', { step: handover.fromStepName })
            }}</span>
            <p class="m-0 whitespace-pre-wrap text-kira-md" data-testid="task-handover-body">{{
              handover.body
            }}</p>
          </div>
        </template>

        <SectionHeading :label="t('space.common.workflow.label')" />
        <PhoneStepList :task="card" :now-ms="nowMs" />

        <template v-if="card.sessionViews.length">
          <SectionHeading :label="t('space.common.sessions.label')" />
          <ul class="m-0 flex list-none flex-col gap-1 px-3 py-2" data-testid="plan-session-list">
            <li
              v-for="view in card.sessionViews"
              :key="view.session.id"
              class="flex items-center gap-2 text-kira-sm"
              data-testid="plan-session"
              :data-kind="view.kind"
            >
              <AdeActivityIcon :kind="view.kind" :size="14" bare />
              <span class="min-w-0 flex-1 truncate text-muted-foreground">{{
                t('mobile.plan.sessionMeta.label', {
                  where: view.tabName,
                  activity: activityLabel(view.kind),
                  ago: formatRelative(view.session.lastActiveAt, nowMs),
                })
              }}</span>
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
          <SectionHeading :label="t('common.module.branches.label')" />
          <ul class="m-0 flex list-none flex-col gap-2 px-3 py-2" data-testid="plan-branches">
            <PhoneBranchRow v-for="branch in card.branches" :key="branch.id" :branch="branch" />
          </ul>
        </template>

        <template v-if="subtasks.length">
          <SectionHeading :label="t('mobile.task.children.title')" />
          <ul class="m-0 flex list-none flex-col p-0" data-testid="task-children">
            <PhoneTaskRow
              v-for="child in subtasks"
              :key="child.task.id"
              :task="child"
              :now-ms="nowMs"
            />
          </ul>
        </template>

        <SectionHeading :label="t('space.common.notes.label')" />
        <p
          class="m-0 whitespace-pre-wrap px-3 py-2 text-kira-md"
          :class="notes ? 'text-fg' : 'text-subtle'"
          data-testid="task-notes"
          >{{
            notes || t('mobile.task.notes.empty')
          }}</p
        >

        <PhoneTimeline :task-id="taskId" />

        <template v-if="taskRuns.length">
          <SectionHeading :label="t('common.scriptRuns.label')" />
          <ul class="m-0 flex list-none flex-col p-0" data-testid="plan-runs">
            <PhoneRunRow v-for="run in taskRuns" :key="run.id" :run="run" />
          </ul>
        </template>
      </template>
    </QueryState>
  </section>
</template>
