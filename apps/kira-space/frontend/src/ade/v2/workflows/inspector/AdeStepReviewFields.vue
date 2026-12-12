<script setup lang="ts">
import SecondaryTabs from '@theme/components/SecondaryTabs.vue';
import { Field, FieldDescription, FieldLabel } from '@theme/components/ui/field';
import { t } from '@theme/i18n';
import type { ReviewStepConfig, WorkflowStep } from '../../wire';

const props = defineProps<{ step: WorkflowStep }>();
const emit = defineEmits<{ patch: [p: Partial<WorkflowStep>] }>();
const sendToItems = [
  {
    value: 'implementer',
    label: t('space.ade.reviewStep.route.implementer.label'),
    testid: 'ade-wf-step-review-send-to-implementer',
  },
  {
    value: 'new',
    label: t('space.ade.reviewStep.route.new.label'),
    testid: 'ade-wf-step-review-send-to-new',
  },
];
function patchReview(p: Partial<ReviewStepConfig>): void {
  if (props.step.review) emit('patch', { review: { ...props.step.review, ...p } });
}
</script>

<template>
  <div v-if="step.review" class="flex flex-col gap-3" data-testid="ade-wf-step-review">
    <Field orientation="responsive">
      <FieldLabel>{{ t('space.ade.workflows.stepInspector.reviewSendTo.label') }}</FieldLabel>
      <SecondaryTabs
        variant="choice"
        size="kira-lg"
        :aria-label="t('space.ade.workflows.stepInspector.reviewSendTo.label')"
        :model-value="step.review.sendTo"
        :items="sendToItems"
        data-testid="ade-wf-step-review-send-to"
        @update:model-value="(v) => patchReview({ sendTo: v === 'new' ? 'new' : 'implementer' })"
      />
    </Field>
    <FieldDescription data-testid="ade-wf-review-note">{{
      t('space.ade.workflows.stepInspector.reviewNote.hint')
    }}</FieldDescription>
  </div>
</template>
