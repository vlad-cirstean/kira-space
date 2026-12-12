<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import TextTooltip from '@theme/components/TextTooltip.vue';
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { Button } from '@theme/components/ui/button';
import { TooltipDisabledTrigger } from '@theme/components/ui/tooltip';
import { t } from '@theme/i18n';
import { useTaskAction } from '@workbench/behaviour/asyncAction';
import { useCopy } from '@workbench/behaviour/clipboard';
import { computed } from 'vue';
import { notifyReviewRepaint } from '../../../repo/git/reviewRepaint';
import { useForwardReviewComments, useReviewForwardText } from '../queries';
import type { ReviewWindowTarget } from '../wire';

// Send puts the open comments in the orchestrator's mailbox; Approve tells it the branch is good.
const props = defineProps<{ target: ReviewWindowTarget; openCount: number }>();
const emit = defineEmits<{ sent: [] }>();

const forwardM = useForwardReviewComments();
const textM = useReviewForwardText();
const { copy: copyText, copied } = useCopy();
const surface = useTaskAction();

const none = computed(() => props.openCount === 0);

async function send(approve: boolean): Promise<void> {
  await surface.run(async () => {
    try {
      await forwardM.mutateAsync({ branchId: props.target.branchId, approve });
      notifyReviewRepaint({
        kind: 'comments',
        repoId: props.target.gitRepoId,
        branch: props.target.branch,
      });
    } finally {
      emit('sent');
    }
  });
}

async function copyComments(): Promise<void> {
  await surface.run(async () => {
    const { text } = await textM.mutateAsync({ branchId: props.target.branchId });
    await copyText(text);
  });
}
</script>

<template>
  <div class="flex-none" data-testid="ade-review-forward-bar">
    <div class="flex items-center gap-2 px-2 py-1.5">
      <TextTooltip :text="none ? t('space.ade.review.forward.none.tooltip') : ''">
        <TooltipDisabledTrigger :disabled="none">
          <Button
            variant="toolbar"
            size="kira"
            :pending="forwardM.isPending.value"
            :disabled="none"
            data-testid="ade-review-forward"
            @click="send(false)"
          >
            <CodiconIcon name="comment-discussion" :size="13" />
            {{ t('space.ade.review.forward.label', { count: openCount }) }}
          </Button>
        </TooltipDisabledTrigger>
      </TextTooltip>
      <TextTooltip :text="t('space.ade.review.approve.tooltip')">
        <Button
          variant="toolbar"
          size="kira"
          :pending="forwardM.isPending.value"
          data-testid="ade-review-approve"
          @click="send(true)"
        >
          <CodiconIcon name="pass" :size="13" />
          {{ t('common.action.approve.label') }}
        </Button>
      </TextTooltip>
      <TextTooltip
        :text="none ? t('space.ade.review.copy.none.tooltip') : t('space.ade.review.copy.tooltip')"
      >
        <TooltipDisabledTrigger :disabled="none">
          <Button
            variant="toolbar"
            size="kira"
            :pending="textM.isPending.value"
            :disabled="none"
            data-testid="ade-review-copy"
            @click="copyComments"
          >
            <CodiconIcon :name="copied ? 'check' : 'copy'" :size="13" />
            {{ copied ? t('common.copy.copied.announce') : t('common.action.copy.label') }}
          </Button>
        </TooltipDisabledTrigger>
      </TextTooltip>
    </div>
    <div v-if="surface.error.value" class="px-2 pb-1.5">
      <Alert variant="error" data-testid="ade-review-send-error"
        ><AlertDescription>{{ surface.error.value }}</AlertDescription></Alert
      >
    </div>
  </div>
</template>
