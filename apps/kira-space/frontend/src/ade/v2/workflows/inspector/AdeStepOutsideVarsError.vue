<script setup lang="ts">
import { FieldError } from '@theme/components/ui/field';
import { t } from '@theme/i18n';
import { computed } from 'vue';
import { usesRepoTokens } from '../../board/workflowForm';

const props = defineProps<{ outsideRepo: boolean; text: string }>();
const show = computed(() => props.outsideRepo && usesRepoTokens(props.text));
</script>

<template>
  <FieldError v-if="show">
    <span data-testid="ade-wf-step-outside-vars-error">{{
      t('space.ade.workflows.stepInspector.outsideVars.error', {
        repo: '{repo}',
        branch: '{branch}',
      })
    }}</span>
  </FieldError>
</template>
