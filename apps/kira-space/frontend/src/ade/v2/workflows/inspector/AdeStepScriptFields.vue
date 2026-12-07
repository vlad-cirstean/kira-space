<script setup lang="ts">
import { Field, FieldDescription, FieldLabel } from '@theme/components/ui/field';
import { Input } from '@theme/components/ui/input';
import { t } from '@theme/i18n';
import { PLACEHOLDER_TOKENS, PLACEHOLDER_TOKENS_OUTSIDE } from '../../board/workflowForm';
import type { WorkflowStep } from '../../wire';
import AdeStepOutsideVarsError from './AdeStepOutsideVarsError.vue';

const props = defineProps<{ step: WorkflowStep }>();
const emit = defineEmits<{ patch: [p: Partial<WorkflowStep>] }>();
const id = `ade-wf-step-command-${props.step.id}`;
</script>

<template>
  <Field>
    <FieldLabel :for="id">{{ t('common.field.command.label') }}</FieldLabel>
    <Input
      :id="id"
      :model-value="step.command"
      :placeholder="t('space.ade.workflows.stepInspector.command.example')"
      class="font-data"
      data-testid="ade-wf-step-command"
      @update:model-value="(v: string | number) => emit('patch', { command: String(v) })"
    />
    <FieldDescription>
      {{
        step.outsideRepo
          ? t('space.ade.workflows.stepInspector.commandOutside.hint', {
              tokens: PLACEHOLDER_TOKENS_OUTSIDE,
            })
          : t('space.ade.workflows.stepInspector.command.hint', { tokens: PLACEHOLDER_TOKENS })
      }}
    </FieldDescription>
    <AdeStepOutsideVarsError :outside-repo="step.outsideRepo" :text="step.command" />
  </Field>
</template>
