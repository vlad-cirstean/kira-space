<script setup lang="ts">
import SecondaryTabs from '@theme/components/SecondaryTabs.vue';
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { Button } from '@theme/components/ui/button';
import { Field, FieldDescription, FieldLabel } from '@theme/components/ui/field';
import { t } from '@theme/i18n';
import { useAsyncAction } from '@workbench/behaviour/asyncAction';
import { errorText } from '@workbench/bridge/codedError';
import { computed, watch } from 'vue';
import { useSettingsStore } from '../../../state/settings';
import type { SettingsPaneProps } from '../../../workbench/settings/types';
import { useExecTools } from '../../state/execTools';
import ExecToolSection from '../exec/ExecToolSection.vue';

// Studio MCP exec settings: what the exec tool may run. Per CLI: install status, default per
// effect, rules; one control for other commands.
const props = defineProps<SettingsPaneProps>();
const settingsStore = useSettingsStore();

const tools = useExecTools(() => props.active);
watch(
  () => props.active,
  (active) => {
    if (active && tools.data.value) void tools.refetch();
  },
);
const list = computed(() => tools.data.value?.tools ?? []);

const execUnknown = useAsyncAction((value: 'allow' | 'ask' | 'deny') =>
  settingsStore.patchSettings({ dbMcp: { execUnknown: value } }),
);
const execUnknownLabel = {
  allow: () => t('studio.project.connectionDialog.mcp.allow.label'),
  ask: () => t('studio.project.connectionDialog.mcp.prompt.label'),
  deny: () => t('common.action.deny.label'),
};
const execUnknownItems = computed(() =>
  (['allow', 'ask', 'deny'] as const).map((value) => ({
    value,
    label: execUnknownLabel[value](),
    disabled: execUnknown.pending.value,
    testid: `settings-db-mcp-exec-unknown-${value}`,
  })),
);
async function onExecUnknown(value: unknown): Promise<void> {
  execUnknown.reset();
  await execUnknown.run(value === 'deny' || value === 'ask' ? value : 'allow');
}
</script>

<template>
  <div class="contents" v-show="active">
    <FieldDescription>{{ t('studio.settings.exec.description') }}</FieldDescription>
    <Alert
      v-if="settingsStore.dbMcp.execRulesInvalid"
      variant="error"
      data-testid="settings-exec-rules-invalid"
    >
      <AlertDescription>{{ t('studio.settings.exec.invalid.body') }}</AlertDescription>
    </Alert>
    <Alert v-if="tools.error.value" variant="error" data-testid="settings-exec-tools-error">
      <AlertDescription>{{ errorText(tools.error.value) }}</AlertDescription>
    </Alert>

    <Field data-testid="settings-db-mcp-exec-unknown-field">
      <FieldLabel>{{ t('studio.settings.dbMcp.execUnknown.label') }}</FieldLabel>
      <SecondaryTabs
        variant="choice"
        size="kira-lg"
        :aria-label="t('studio.settings.dbMcp.execUnknown.label')"
        :model-value="settingsStore.dbMcp.execUnknown"
        :items="execUnknownItems"
        data-testid="settings-db-mcp-exec-unknown"
        @update:model-value="onExecUnknown"
      />
      <FieldDescription data-testid="settings-db-mcp-exec-unknown-hint">{{
        t(`studio.settings.dbMcp.execUnknown.${settingsStore.dbMcp.execUnknown}.body`)
      }}</FieldDescription>
      <Alert
        v-if="execUnknown.error.value"
        variant="error"
        data-testid="settings-db-mcp-exec-unknown-error"
      >
        <AlertDescription>{{ execUnknown.error.value }}</AlertDescription>
      </Alert>
    </Field>

    <ExecToolSection v-for="tool in list" :key="tool.binary" :tool="tool" />

    <div>
      <Button
        variant="dialog"
        size="kira-lg"
        :pending="tools.isFetching.value"
        data-testid="settings-exec-tools-refresh"
        @click="tools.refetch()"
      >
        {{ t('common.action.refresh.label') }}
      </Button>
    </div>
  </div>
</template>
