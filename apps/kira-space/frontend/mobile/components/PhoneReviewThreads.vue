<script setup lang="ts">
import { useTaskReviewComments } from '@ade/readQueries';
import type { ReviewBranchComments } from '@ade/wire';
import type { ReviewComment, ReviewCommentState } from '@kira/git-ipc';
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { Button } from '@theme/components/ui/button';
import { Collapsible, CollapsibleContent } from '@theme/components/ui/collapsible';
import { t } from '@theme/i18n';
import { useTaskAction } from '@workbench/behaviour/asyncAction';
import { storeToRefs } from 'pinia';
import { computed, ref } from 'vue';
import { useAuthStore } from '../state/auth';
import { newIntentKey, useAdeWrites } from '../state/useAdeWrites';
import PermissionHint from './PermissionHint.vue';
import PhoneReviewThread from './PhoneReviewThread.vue';
import PhoneSection from './PhoneSection.vue';
import ReplySheet from './ReplySheet.vue';

// The task's review comment threads per branch: read, reply, resolve, reopen and send. New
// comments need the diff, which only the computer has.
const props = defineProps<{ taskId: string }>();

const query = useTaskReviewComments(() => props.taskId);
const { permissions } = storeToRefs(useAuthStore());
const writes = useAdeWrites();
const surface = useTaskAction();

const branches = computed(() =>
  (query.data.value?.branches ?? [])
    .filter((b) => b.comments.length > 0)
    .map((b) => ({
      ...b,
      current: b.comments.filter((c) => c.state !== 'addressed'),
      resolved: b.comments.filter((c) => c.state === 'addressed'),
    })),
);
const unresolved = computed(() => branches.value.reduce((n, b) => n + b.current.length, 0));

const resolvedOpen = ref<Record<string, boolean>>({});
const replying = ref<{ branchId: string; id: string; context: string } | null>(null);

function setState(branch: ReviewBranchComments, id: string, state: ReviewCommentState): void {
  void surface.run(() =>
    writes.setReviewCommentState.mutateAsync({
      branchId: branch.branchId,
      id,
      state,
      key: newIntentKey(),
    }),
  );
}

function startReply(branch: ReviewBranchComments, comment: ReviewComment): void {
  replying.value = { branchId: branch.branchId, id: comment.id, context: comment.path };
}

function sendReply(text: string, key: string): Promise<unknown> {
  const to = replying.value;
  return writes.replyReviewComment.mutateAsync({
    branchId: to?.branchId ?? '',
    id: to?.id ?? '',
    text,
    key,
  });
}

function send(branchId: string): void {
  void surface.run(() => writes.sendReviewComments.mutateAsync({ branchId, key: newIntentKey() }));
}
</script>

<template>
  <Alert v-if="query.error.value && !query.data.value" variant="error" strip>
    <AlertDescription>{{ query.error.value.message }}</AlertDescription>
  </Alert>
  <PhoneSection
    v-if="branches.length"
    :label="t('mobile.reviewThreads.title')"
    :count="unresolved"
    heading-testid="phone-review-title"
    data-testid="phone-review"
  >
    <PermissionHint v-if="!permissions.write" :what="t('mobile.reviewThreads.writeOff.hint')" />
    <PermissionHint
      v-if="!permissions.agentInput"
      :what="t('mobile.reviewThreads.agentInputOff.hint')"
    />
    <Alert v-if="surface.error.value" variant="error" strip data-testid="phone-review-error">
      <AlertDescription>{{ surface.error.value }}</AlertDescription>
    </Alert>
    <div
      v-for="branch in branches"
      :key="branch.branchId"
      class="flex flex-col"
      data-testid="phone-review-branch"
      :data-branch-id="branch.branchId"
    >
      <span class="break-all px-3 pt-2 text-kira-sm text-muted-foreground"
        >{{ branch.repo }} · {{ branch.branch }}</span
      >
      <ul v-if="branch.current.length" class="m-0 flex list-none flex-col gap-2 px-3 py-2">
        <PhoneReviewThread
          v-for="comment in branch.current"
          :key="comment.id"
          :comment="comment"
          :can-write="permissions.write"
          @resolve="setState(branch, comment.id, 'addressed')"
          @reopen="setState(branch, comment.id, 'open')"
          @reply="startReply(branch, comment)"
        />
      </ul>
      <Collapsible
        v-if="branch.resolved.length"
        :open="resolvedOpen[branch.branchId] ?? false"
        @update:open="(v) => (resolvedOpen[branch.branchId] = v)"
      >
        <PhoneSection
          collapsible
          :label="t('common.reviewThread.resolvedGroup.label', { count: branch.resolved.length })"
          :expanded="resolvedOpen[branch.branchId] ?? false"
          heading-testid="phone-review-resolved"
        >
          <CollapsibleContent>
            <ul class="m-0 flex list-none flex-col gap-2 px-3 py-2">
              <PhoneReviewThread
                v-for="comment in branch.resolved"
                :key="comment.id"
                :comment="comment"
                :can-write="permissions.write"
                @resolve="setState(branch, comment.id, 'addressed')"
                @reopen="setState(branch, comment.id, 'open')"
                @reply="startReply(branch, comment)"
              />
            </ul>
          </CollapsibleContent>
        </PhoneSection>
      </Collapsible>
      <div v-if="permissions.agentInput" class="flex flex-col gap-1 px-3 py-2">
        <Button
          size="touch"
          variant="dialog-primary"
          :disabled="branch.unsent === 0 || branch.sendBlocked !== ''"
          :pending="
            writes.sendReviewComments.isPending.value &&
            writes.sendReviewComments.variables.value?.branchId === branch.branchId
          "
          data-testid="phone-review-send"
          @click="send(branch.branchId)"
        >
          {{ t('space.ade.review.forward.label', { count: branch.unsent }) }}
        </Button>
        <span
          v-if="branch.sendBlocked"
          class="text-kira-sm text-muted-foreground"
          data-testid="phone-review-blocked"
          >{{
            branch.sendBlocked
          }}</span
        >
      </div>
    </div>
    <ReplySheet
      :open="replying !== null"
      :title="t('mobile.reviewThreads.reply.title')"
      :context="replying?.context ?? ''"
      :send="sendReply"
      @close="replying = null"
    />
  </PhoneSection>
</template>
