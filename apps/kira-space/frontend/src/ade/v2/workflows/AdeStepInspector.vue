<script setup lang="ts">
import SecondaryTabs from '@theme/components/SecondaryTabs.vue';
import StatusDot from '@theme/components/StatusDot.vue';
import { Card } from '@theme/components/ui/card';
import { FieldDescription } from '@theme/components/ui/field';
import { Input } from '@theme/components/ui/input';
import { Label } from '@theme/components/ui/label';
import VarText from '@theme/components/VarText.vue';
import { t } from '@theme/i18n';
import { useConfirmDialogStore } from '@workbench/state/confirmDialog';
import { computed } from 'vue';
import { finishVars, previewTextParts } from '../board/runMessage';
import { hasContent, kindLabel, STEP_KINDS, withKind } from '../board/workflowForm';
import { useAdePromptPreview } from '../queries';
import { useAdeWorkflowDraftStore } from '../state/adeWorkflowDraft';
import type { StepKind, WorkflowStep } from '../wire';
import AdeInspectorSection from './inspector/AdeInspectorSection.vue';
import AdeStepAdvanced from './inspector/AdeStepAdvanced.vue';
import AdeStepAgentFields from './inspector/AdeStepAgentFields.vue';
import AdeStepEndFields from './inspector/AdeStepEndFields.vue';
import AdeStepManualFields from './inspector/AdeStepManualFields.vue';
import AdeStepReviewFields from './inspector/AdeStepReviewFields.vue';
import AdeStepRunFields from './inspector/AdeStepRunFields.vue';
import AdeStepSandbox from './inspector/AdeStepSandbox.vue';
import AdeStepScriptFields from './inspector/AdeStepScriptFields.vue';

const props = defineProps<{ step: WorkflowStep }>();
const draft = useAdeWorkflowDraftStore();
const confirm = useConfirmDialogStore();
const patch = (p: Partial<WorkflowStep>): void => draft.patchStep(props.step.id, p);

const kindItems = computed(() =>
  STEP_KINDS.map((k) => ({
    value: k,
    label: kindLabel(k),
    testid: `ade-wf-step-kind-${k}`,
  })),
);
const CLEARED = {
  prompt: 'common.prompt.label',
  command: 'common.field.command.label',
  sessionPrompt: 'space.ade.workflows.stepInspector.prompt.aria',
  smartScript: 'common.smartScript.label',
} as const;
async function setKind(v: string): Promise<void> {
  const kind = v as StepKind;
  if (kind === props.step.kind) return;
  const lost = hasContent(props.step);
  if (lost) {
    const ok = await confirm.confirm({
      title: t('space.ade.workflows.stepInspector.kindChange.title'),
      message: t('space.ade.workflows.stepInspector.kindChange.body', {
        field: t(CLEARED[lost as keyof typeof CLEARED]).toLowerCase(),
      }),
      confirmLabel: t('space.ade.workflows.stepInspector.kindChange.title'),
      tone: 'danger',
    });
    if (!ok) return;
  }
  draft.replaceStep(withKind(props.step, kind));
}

const finishPreview = useAdePromptPreview('headless.finishStep.suffix', () =>
  finishVars(props.step.results),
);
const finish = computed(() => previewTextParts(finishPreview.data.value?.parts ?? []));
const id = (k: string): string => `ade-wf-step-${k}-${props.step.id}`;
</script>

<template>
  <div
    class="flex h-full min-h-0 flex-col"
    data-testid="ade-wf-step"
    :data-step-id="step.id"
    :data-kind="step.kind"
  >
    <div class="flex flex-col gap-2 px-3 pt-3 pb-2">
      <div class="flex items-center gap-2 text-kira-sm text-subtle">
        <StatusDot tone="muted" />
      </div>
      <Label :for="id('name')" class="sr-only">{{
        t('space.ade.workflows.stepInspector.name.aria')
      }}</Label>
      <Input
        :id="id('name')"
        :model-value="step.name"
        appearance="inline"
        class="min-w-0 font-medium"
        data-testid="ade-wf-step-name"
        @update:model-value="(v: string | number) => patch({ name: String(v) })"
      />
      <SecondaryTabs
        variant="choice"
        :aria-label="t('common.field.kind.label')"
        :model-value="step.kind"
        :items="kindItems"
        data-testid="ade-wf-step-kind"
        @update:model-value="setKind"
      />
    </div>

    <div class="@container min-h-0 flex-1 overflow-auto px-3 pt-2 pb-3">
      <div class="flex flex-col gap-4">
        <AdeInspectorSection name="what" :title="t('space.ade.workflows.stepInspector.what.title')">
          <AdeStepAgentFields v-if="step.kind === 'agent'" :step="step" @patch="patch" />
          <AdeStepScriptFields v-else-if="step.kind === 'script'" :step="step" @patch="patch" />
          <AdeStepReviewFields v-else-if="step.kind === 'review'" :step="step" @patch="patch" />
          <AdeStepManualFields v-else :step="step" @patch="patch" />
        </AdeInspectorSection>

        <AdeInspectorSection
          v-if="step.kind !== 'manual'"
          name="where"
          :title="t('common.action.run.label')"
        >
          <AdeStepRunFields :step="step" @patch="patch" />
        </AdeInspectorSection>

        <AdeInspectorSection
          v-if="step.kind !== 'manual' || step.session"
          name="sandbox"
          :title="t('space.ade.workflows.stepInspector.sandbox.title')"
        >
          <AdeStepSandbox
            :sandbox="step.sandbox"
            :step-id="step.id"
            :kind="step.kind"
            @patch="(sandbox) => patch({ sandbox })"
          />
        </AdeInspectorSection>

        <AdeInspectorSection name="end" :title="t('space.ade.workflows.stepInspector.end.title')">
          <FieldDescription v-if="step.kind === 'manual'" data-testid="ade-wf-manual-end">{{
            t('space.ade.workflows.stepInspector.endManual.hint')
          }}</FieldDescription>
          <template v-else>
            <AdeStepEndFields :step="step" @patch="patch" />
            <template v-if="step.kind === 'agent'">
              <FieldDescription>{{
                t('space.ade.workflows.stepInspector.finishNote.hint')
              }}</FieldDescription>
              <Card data-testid="ade-wf-finish-note">
                <FieldDescription><VarText :parts="finish" /></FieldDescription>
              </Card>
            </template>
          </template>
        </AdeInspectorSection>

        <AdeInspectorSection collapsible name="advanced" :title="t('common.advanced.label')">
          <AdeStepAdvanced :step="step" @patch="patch" />
        </AdeInspectorSection>
      </div>
    </div>
  </div>
</template>
