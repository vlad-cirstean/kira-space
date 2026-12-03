<script setup lang="ts">
import type { ApiCollectionFileModel, ApiEnvironmentFileModel } from '@shared/domain/apiConfig';
import { t } from '@theme/i18n';
import ConfigFileDialog from '@workbench/config/ConfigFileDialog.vue';
import { configName } from '@workbench/config/configName';
import { useConfigFormDraft } from '@workbench/config/useConfigFormDraft';
import { computed, ref, watch } from 'vue';
import ApiAgentAccessForm from './ApiAgentAccessForm.vue';
import EnvironmentFields from './EnvironmentFields.vue';
import { useApiFile, useApiForm, useSaveApiFile } from './state/apiFileQueries';
import { useApiVariablesDialogStore } from './state/apiVariablesDialog';
import UnusedSecrets from './UnusedSecrets.vue';
import { FILE_FIELDS, VARIABLES_SECTION_POINTERS, type VariablesSection } from './variablesForm';

// An environment file's form (name, description, colour, agent access) and any file's YAML, over one
// draft. Save sends the hash of the text the draft was edited from; a file changed elsewhere is
// refused with Reload and Overwrite. Values are edited in the Variables tab.
type FileModel = ApiEnvironmentFileModel | ApiCollectionFileModel;

const dialogStore = useApiVariablesDialogStore();
const query = useApiFile(() => dialogStore.file);
const save = useSaveApiFile();
const applyForm = useApiForm(() => dialogStore.file ?? '');

const detail = computed(() => query.data.value);
const isEnvironment = computed(() => detail.value?.kind === 'environment');
const draft = useConfigFormDraft<FileModel>({
  file: () => (detail.value ? { text: detail.value.text, hash: detail.value.hash } : undefined),
  form: applyForm,
  save: (text, baseHash) => save.mutateAsync({ file: detail.value?.file ?? '', text, baseHash }),
  refetch: async () => {
    const fresh = (await query.refetch()).data;
    return fresh ? { text: fresh.text, hash: fresh.hash } : undefined;
  },
  fields: FILE_FIELDS,
});

const section = ref<VariablesSection>('yaml');
watch(
  () => [dialogStore.file, detail.value?.kind] as const,
  () => {
    section.value = isEnvironment.value ? dialogStore.tab : 'yaml';
  },
  { immediate: true },
);

const sections = computed<VariablesSection[]>(() =>
  isEnvironment.value ? ['environment', 'agent', 'yaml'] : ['yaml'],
);
const LABEL = {
  environment: () => t('common.field.environment.label'),
  agent: () => t('studio.project.connectionDialog.mcp.access.label'),
  yaml: () => t('common.yaml.label'),
} as const satisfies Record<VariablesSection, () => string>;
const items = computed(() =>
  sections.value.map((id) => ({ value: id, label: LABEL[id](), testid: `api-tab-${id}` })),
);

const model = computed(() => draft.model.value);

function close(): void {
  dialogStore.close();
}
</script>

<template>
  <ConfigFileDialog
    v-model:section="section"
    :draft="draft"
    :query="query"
    :title="
      t('studio.api.variablesDialog.title', {
        name: model?.name ?? configName(detail?.file ?? ''),
      })
    "
    testid-prefix="api-variables"
    :sections="items"
    :tabs-aria="t('studio.api.variablesDialog.tabs.aria')"
    :yaml-aria="t('studio.api.variablesDialog.file.aria')"
    :pointers="VARIABLES_SECTION_POINTERS"
    :last-good="detail?.lastGood"
    :last-good-hint="t('studio.api.config.lastGood.hint')"
    :problem="detail?.problem"
    @close="close"
  >
    <template #form="{ section: current }">
      <EnvironmentFields
        v-if="current === 'environment' && isEnvironment"
        v-model="draft.model.value as ApiEnvironmentFileModel"
        :error-for="draft.errorFor"
      />
      <ApiAgentAccessForm
        v-else-if="current === 'agent' && isEnvironment"
        v-model="draft.model.value as ApiEnvironmentFileModel"
        :error-for="draft.errorFor"
      />
    </template>
    <template #yaml-after><UnusedSecrets /></template>
  </ConfigFileDialog>
</template>
