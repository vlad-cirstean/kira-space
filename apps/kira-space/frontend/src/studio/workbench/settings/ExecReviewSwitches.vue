<script setup lang="ts">
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { Field, FieldContent, FieldDescription, FieldLabel } from '@theme/components/ui/field';
import { Switch } from '@theme/components/ui/switch';
import { t } from '@theme/i18n';
import { useAsyncAction } from '@workbench/behaviour/asyncAction';
import { computed } from 'vue';
import type { ExecTool } from '../../../state/execToolsDomain';
import { useSettingsStore } from '../../../state/settings';
import type { ExecReview } from '../../../state/settingsDomain';

// One switch per effect: hold that effect's output for the user's review before the agent gets it.
// Each write sends the whole map, like the other instant settings here.
const props = defineProps<{ tool: ExecTool }>();
const settingsStore = useSettingsStore();

const review = computed<ExecReview>(
  () =>
    settingsStore.dbMcp.execReview[props.tool.binary] ?? {
      read: false,
      write: false,
      destructive: false,
    },
);
const write = useAsyncAction((next: Record<string, ExecReview>) =>
  settingsStore.patchSettings({ dbMcp: { execReview: next } }),
);
const id = (effect: string): string => `settings-exec-review-${props.tool.binary}-${effect}`;
function set(effect: keyof ExecReview, on: boolean): void {
  write.run({
    ...settingsStore.dbMcp.execReview,
    [props.tool.binary]: { ...review.value, [effect]: on },
  });
}
</script>

<template>
  <Field v-for="effect in tool.effects" :key="effect" orientation="horizontal">
    <Switch
      :id="id(effect)"
      :model-value="review[effect as keyof ExecReview]"
      :disabled="write.pending.value"
      :data-testid="id(effect)"
      @update:model-value="(v) => set(effect as keyof ExecReview, v === true)"
    />
    <FieldContent>
      <FieldLabel :for="id(effect)">{{
        t('studio.settings.exec.review.label', { effect })
      }}</FieldLabel>
      <FieldDescription>{{
        t('studio.settings.exec.review.description', { effect })
      }}</FieldDescription>
    </FieldContent>
  </Field>
  <Alert
    v-if="write.error.value"
    variant="error"
    :data-testid="`settings-exec-review-error-${tool.binary}`"
  >
    <AlertDescription>{{ write.error.value }}</AlertDescription>
  </Alert>
</template>
