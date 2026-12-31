<script setup lang="ts">
import type { ReviewComment } from '@kira/git-ipc';
import { Badge } from '@theme/components/ui/badge';
import { Button } from '@theme/components/ui/button';
import { t } from '@theme/i18n';
import { computed } from 'vue';
import { type ReviewThreadState, reviewThreadState } from '../state/reviewThreadState';
import PhoneListRow from './PhoneListRow.vue';

const props = defineProps<{ comment: ReviewComment; canWrite: boolean }>();
const emit = defineEmits<{ resolve: []; reopen: []; reply: [] }>();

const STATE = {
  open: { label: 'common.action.open.label', variant: 'default' },
  sent: { label: 'git.review.comments.state.sent.label', variant: 'info' },
  answered: { label: 'git.review.comments.state.answered.label', variant: 'warn' },
  resolved: { label: 'git.review.comments.state.resolved.label', variant: 'ok' },
} as const satisfies Record<ReviewThreadState, unknown>;

const state = computed(() => reviewThreadState(props.comment));
const lines = computed(() => {
  const { start, end } = props.comment.range;
  return start === end
    ? t('git.review.comments.line.example', { start })
    : t('git.review.comments.lineRange.example', { start, end });
});
// An unsent comment without replies has nothing to answer yet.
const replyable = computed(() => props.comment.sentAt !== null || props.comment.replies.length > 0);
</script>

<template>
  <PhoneListRow data-testid="phone-review-thread" :data-comment-id="comment.id">
    <span class="flex items-start justify-between gap-2 text-kira-sm">
      <span class="min-w-0 break-all font-data text-muted-foreground"
        >{{ comment.path }} {{ lines }}</span
      >
      <Badge :variant="STATE[state].variant" data-testid="phone-review-state">{{
        t(STATE[state].label)
      }}</Badge>
    </span>
    <p class="m-0 whitespace-pre-wrap break-words text-kira-md text-fg">{{ comment.body }}</p>
    <div
      v-for="reply in comment.replies"
      :key="reply.id"
      class="border-l-2 border-border pl-2 text-kira-sm"
      data-testid="phone-review-reply"
      :data-author="reply.author"
    >
      <span class="block text-muted-foreground">{{
        reply.author === 'agent' ? t('common.origin.agent.label') : t('common.picker.you.label')
      }}</span>
      <p class="m-0 whitespace-pre-wrap break-words text-fg">{{ reply.body }}</p>
    </div>
    <span v-if="canWrite" class="flex flex-wrap justify-end gap-2">
      <Button
        v-if="replyable"
        size="touch"
        variant="dialog"
        data-testid="phone-review-reply-open"
        @click="emit('reply')"
      >
        {{ t('space.common.reply.label') }}
      </Button>
      <Button
        v-if="state === 'resolved'"
        size="touch"
        variant="dialog"
        data-testid="phone-review-reopen"
        @click="emit('reopen')"
      >
        {{ t('common.action.reopen.label') }}
      </Button>
      <Button
        v-else
        size="touch"
        variant="dialog"
        data-testid="phone-review-resolve"
        @click="emit('resolve')"
      >
        {{ t('git.review.comments.resolve.label') }}
      </Button>
    </span>
  </PhoneListRow>
</template>
