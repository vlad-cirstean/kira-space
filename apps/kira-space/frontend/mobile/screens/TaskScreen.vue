<script setup lang="ts">
import AdeActivityIcon from '@ade/AdeActivityIcon.vue';
import { activityKind, activityLabel } from '@ade/activity';
import AdeTaskSteps from '@ade/details/AdeTaskSteps.vue';
import { toolLabel } from '@ade/details/timelineLine';
import AdeBranchFoldToggle from '@ade/plan/AdeBranchFoldToggle.vue';
import { TASK_KEY } from '@ade/plan/taskGrid';
import AdeLastSaid from '@ade/sessions/AdeLastSaid.vue';
import AdeSessionHead from '@ade/sessions/AdeSessionHead.vue';
import { type SessionView, sessionAgoAt } from '@ade/sessions/sessionView';
import DetailHeader from '@theme/components/DetailHeader.vue';
import EmptyState from '@theme/components/EmptyState.vue';
import InlineState from '@theme/components/InlineState.vue';
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { Button } from '@theme/components/ui/button';
import { formatRelative } from '@theme/format';
import { t } from '@theme/i18n';
import { rowMeta } from '@theme/lib/rowVariants';
import { useTaskAction } from '@workbench/behaviour/asyncAction';
import ColourBand from '@workbench/components/ColourBand.vue';
import QueryState from '@workbench/components/QueryState.vue';
import { storeToRefs } from 'pinia';
import { computed, ref, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import PermissionHint from '../components/PermissionHint.vue';
import PhoneBackButton from '../components/PhoneBackButton.vue';
import PhoneBranchRow from '../components/PhoneBranchRow.vue';
import PhoneKiraAsks from '../components/PhoneKiraAsks.vue';
import PhoneListRow from '../components/PhoneListRow.vue';
import PhoneOrchestratorStart from '../components/PhoneOrchestratorStart.vue';
import PhoneReviewThreads from '../components/PhoneReviewThreads.vue';
import PhoneRunRow from '../components/PhoneRunRow.vue';
import PhoneSection from '../components/PhoneSection.vue';
import PhoneTaskActions from '../components/PhoneTaskActions.vue';
import PhoneTaskChips from '../components/PhoneTaskChips.vue';
import PhoneTaskFacts from '../components/PhoneTaskFacts.vue';
import PhoneTaskRow from '../components/PhoneTaskRow.vue';
import PhoneTimeline from '../components/PhoneTimeline.vue';
import ReplySheet from '../components/ReplySheet.vue';
import { useAuthStore } from '../state/auth';
import { newIntentKey, useAdeWrites } from '../state/useAdeWrites';
import { usePhoneBoard } from '../state/usePhoneBoard';
import { usePhoneRuns } from '../state/usePhoneStatus';

// One task, all of it on one scrolling page. Main sections first, as on the desktop Main tab; then
// Activity: notes and task events, as on the desktop Activity tab.
const route = useRoute();
const router = useRouter();
const { model, held, boardQuery, nowMs } = usePhoneBoard();
const { permissions } = storeToRefs(useAuthStore());
const replying = ref<{ sessionId: string; context: string } | null>(null);
const writes = useAdeWrites();
const attaching = useTaskAction();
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
/** A session asking a question in its terminal; a held approval is answered on Approvals. */
function asks(view: SessionView): boolean {
  return view.session.mode === 'tui' && view.kind === 'input' && !held.value.has(view.session.id);
}
const replyOff = computed(
  () => !permissions.value.agentInput && (card.value?.sessionViews.some(asks) ?? false),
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

function sendReply(message: string, key: string): Promise<unknown> {
  const sessionId = replying.value?.sessionId ?? '';
  return writes.sendReply.mutateAsync({ sessionId, message, key });
}

function attach(codeRepoId: string, path: string): void {
  void attaching.run(() =>
    writes.attachWorktree.mutateAsync({
      taskId: taskId.value,
      codeRepoId,
      path,
      key: newIntentKey(),
    }),
  );
}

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
        <Button size="touch" as-child variant="dialog">
          <RouterLink to="/plan">{{ t('mobile.task.gone.link.label') }}</RouterLink>
        </Button>
      </EmptyState>
      <template v-else-if="card && model">
        <ColourBand :hue="card.hue">
          <header
            class="flex items-start gap-2 border-b border-border px-3 py-3"
            data-testid="task-head"
          >
            <PhoneBackButton data-testid="task-back" @click="back" />
            <DetailHeader
              flush
              wrap
              :title="card.title"
              title-testid="task-title"
              class="min-w-0 flex-1"
            >
              <template v-if="card.jira" #meta>
                <span :class="TASK_KEY" data-testid="task-issue">{{ card.jira }}</span>
              </template>
              <span class="flex flex-wrap items-center gap-1.5 text-kira-sm">
                <PhoneTaskChips :task="card" />
                <Button v-if="hostUrl" as-child variant="link" size="inline" class="text-kira-sm">
                  <a
                    :href="hostUrl"
                    target="_blank"
                    rel="noopener noreferrer"
                    data-testid="task-host-link"
                    >{{
                      t('common.action.open.label')
                    }}</a
                  >
                </Button>
              </span>
              <PhoneOrchestratorStart :task="card" />
            </DetailHeader>
          </header>
        </ColourBand>

        <AdeTaskSteps :task-id="taskId" class="px-3 py-2" />
        <PhoneTaskFacts :task="card" :parent="parent" />
        <PhoneTaskActions :task="card" />

        <PhoneKiraAsks :task-id="taskId" />

        <PhoneSection v-if="card.sessionViews.length" :label="t('space.common.sessions.label')">
          <PermissionHint v-if="replyOff" :what="t('mobile.needs.replyOff.hint')" />
          <ul class="m-0 flex list-none flex-col gap-1 px-3 py-2" data-testid="plan-session-list">
            <li
              v-for="view in card.sessionViews"
              :key="view.session.id"
              class="flex flex-wrap items-center justify-end gap-2 text-kira-sm"
              data-testid="plan-session"
              :data-kind="view.kind"
            >
              <span
                class="flex min-w-0 flex-col"
                :class="permissions.agentInput && asks(view) ? 'basis-full' : 'flex-1'"
              >
                <AdeSessionHead
                  :kind="view.kind"
                  :icon="view.agentIcon"
                  :name="view.tabName"
                  :ago="formatRelative(sessionAgoAt(view.session), nowMs)"
                  ><span class="shrink-0" :class="rowMeta">{{
                    activityLabel(view.kind)
                  }}</span></AdeSessionHead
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
                v-if="permissions.agentInput && asks(view)"
                size="touch"
                variant="dialog-primary"
                data-testid="plan-reply"
                @click="replying = { sessionId: view.session.id, context: view.tabName }"
              >
                {{ t('space.common.reply.label') }}
              </Button>
              <Button
                v-if="
                  permissions.agentInput &&
                  view.session.mode === 'tui' &&
                  view.session.state === 'running'
                "
                size="touch"
                as-child
                variant="dialog"
                class="gap-2"
              >
                <RouterLink
                  :to="{ name: 'terminal', params: { sessionId: view.session.id } }"
                  data-testid="plan-terminal"
                  :data-activity="activityKind(view.session)"
                >
                  <AdeActivityIcon :kind="activityKind(view.session)" bare />
                  {{ t('common.module.terminal.label') }}</RouterLink
                >
              </Button>
            </li>
          </ul>
          <ReplySheet
            :open="replying !== null"
            :title="t('mobile.reply.dialog.title')"
            :send="sendReply"
            :context="replying?.context ?? ''"
            @close="replying = null"
          />
        </PhoneSection>

        <PhoneSection
          v-if="card.branches.length || card.unattached.length"
          :label="t('common.module.branches.label')"
        >
          <PhoneListRow
            v-for="worktree in card.unattached"
            :key="worktree.path"
            as="div"
            data-testid="task-unattached"
          >
            <span class="text-kira-md text-fg">{{
              t('space.ade.needs.what.worktreeUnattached.label', {
                path: worktree.path,
                branch: worktree.branch,
              })
            }}</span>
            <Button
              v-if="permissions.write"
              size="touch"
              variant="dialog"
              class="self-start"
              :pending="attaching.pending.value"
              data-testid="task-unattached-attach"
              @click="attach(worktree.codeRepoId, worktree.path)"
            >
              {{ t('common.action.attach.label') }}
            </Button>
          </PhoneListRow>
          <Alert v-if="attaching.error.value" variant="error" strip data-testid="needs-error">
            <AlertDescription>{{ attaching.error.value }}</AlertDescription>
          </Alert>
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
        </PhoneSection>

        <PhoneReviewThreads :task-id="taskId" />

        <PhoneSection v-if="subtasks.length" :label="t('mobile.task.children.title')">
          <ul class="m-0 flex list-none flex-col gap-2 px-3 py-2" data-testid="task-children">
            <PhoneTaskRow
              v-for="child in subtasks"
              :key="child.task.id"
              :task="child"
              :now-ms="nowMs"
            />
          </ul>
        </PhoneSection>

        <PhoneSection v-if="taskRuns.length" :label="t('common.scriptRuns.label')">
          <ul class="m-0 flex list-none flex-col p-0" data-testid="plan-runs">
            <PhoneRunRow v-for="run in taskRuns" :key="run.id" :run="run" />
          </ul>
        </PhoneSection>

        <PhoneSection
          :label="t('common.activity.label')"
          heading-testid="task-activity-title"
          data-testid="task-activity"
        >
          <p
            v-if="notes"
            class="m-0 whitespace-pre-wrap px-3 py-2 text-kira-md text-fg"
            data-testid="task-notes"
            >{{
              notes
            }}</p
          >
          <div v-else class="px-1.5 py-1" data-testid="task-notes">
            <InlineState kind="empty">{{ t('mobile.task.notes.empty') }}</InlineState>
          </div>

          <PhoneTimeline :task-id="taskId" />
        </PhoneSection>
      </template>
    </QueryState>
  </section>
</template>
