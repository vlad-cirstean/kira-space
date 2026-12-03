<script setup lang="ts">
import { proofMarkdownPayloadSchema } from '@shared/domain/proof';
import { FieldDescription } from '@theme/components/ui/field';
import { t } from '@theme/i18n';
import { errorText } from '@workbench/bridge/codedError';
import { computed } from 'vue';
import ProofMarkdown from '../../../studio/proof/ProofMarkdown.vue';
import { useProofStep } from '../../../studio/proof/queries';

// One markdown step drawn inline at full height. `diagramRender.ts` lazy-imports mermaid, so it stays out of the main chunk.
const props = defineProps<{ proofId: string; rev: number; ordinal: number; description: string }>();
const step = useProofStep(
  () => props.proofId,
  () => props.rev,
  () => props.ordinal,
);
const parsed = computed(() => {
  if (!step.data.value) return null;
  const r = proofMarkdownPayloadSchema.safeParse(step.data.value.data);
  return r.success ? r.data : null;
});
</script>

<template>
  <div class="rounded-kira-sm border" :data-ordinal="ordinal" data-testid="ade-proof-markdown">
    <ProofMarkdown
      v-if="parsed"
      :payload="parsed"
      :description="description"
      :seed="{ top: 0, left: 0 }"
      fit="content"
    />
    <FieldDescription v-else-if="step.error.value" class="p-2">
      {{ errorText(step.error.value) }}
    </FieldDescription>
    <FieldDescription v-else-if="step.data.value" class="p-2">
      {{ t('studio.proof.markdown.invalid.title') }}
    </FieldDescription>
  </div>
</template>
