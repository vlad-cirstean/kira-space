<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import TooltipIconButton from '@theme/components/TooltipIconButton.vue';
import { Alert, AlertAction, AlertDescription } from '@theme/components/ui/alert';
import { Button } from '@theme/components/ui/button';
import { t } from '@theme/i18n';
import { ICON } from '@theme/icons';
import { useEnvironmentsStore } from '@workbench/environments/store';
import { computed } from 'vue';
import { useCollectionsStore } from './state/collections';

const collectionsStore = useCollectionsStore();
const environmentsStore = useEnvironmentsStore();

// Each warning is the app quietly diverging from the file (script not run, auth dropped). No
// preview dialog; deleting the collection undoes.
const result = computed(() => collectionsStore.importResult);

const tone = computed(() => {
  const files = result.value?.files ?? [];
  if (files.some((f) => f.kind === '')) return 'error';
  const warned = files.some((f) => (f.collection ?? f.environment)?.warnings.length);
  return warned ? 'warn' : 'info';
});

/** Secrets the import referenced but could not fill: set them in the Variables tab. */
const unsetSecrets = computed(() =>
  (result.value?.files ?? []).flatMap((f) => (f.collection ?? f.environment)?.secretsUnset ?? []),
);

interface FileLine {
  key: string;
  kind: string;
  text: string;
  warnings: { kind: string; detail: string }[];
}

const lines = computed<FileLine[]>(() =>
  (result.value?.files ?? []).map((f) => {
    if (f.collection) {
      const r = f.collection;
      return {
        key: f.path,
        kind: 'collection',
        text: t('studio.api.importReport.summary.description', {
          name: r.name,
          requests: t('studio.api.importReport.requests.label', { count: r.requests }),
          folders: t('studio.api.importReport.folders.label', { count: r.folders }),
        }),
        warnings: r.warnings,
      };
    }
    if (f.environment) {
      const r = f.environment;
      return {
        key: f.path,
        kind: 'environment',
        text: t('studio.api.importReport.environment.description', {
          name: r.name,
          variables: t('common.field.variableCount.label', { count: r.variables }),
        }),
        warnings: r.warnings,
      };
    }
    return {
      key: f.path,
      kind: 'failed',
      text: t('studio.api.importReport.failed.error', { file: f.fileName, detail: f.error ?? '' }),
      warnings: [],
    };
  }),
);
</script>

<template>
  <Alert v-if="result" :variant="tone" strip data-testid="import-report">
    <div class="flex min-w-0 flex-col gap-1">
      <div
        v-for="line in lines"
        :key="line.key"
        class="flex min-w-0 flex-col gap-0.5"
        data-testid="import-report-file"
        :data-kind="line.kind"
      >
        <div data-testid="import-report-summary">{{ line.text }}</div>
        <ul v-if="line.warnings.length > 0" class="m-0 flex flex-col gap-0.5 pl-2">
          <li v-for="warning in line.warnings" :key="warning.kind" :data-kind="warning.kind">
            {{ warning.detail }}
          </li>
        </ul>
      </div>
      <div
        v-if="unsetSecrets.length > 0"
        class="flex min-w-0 items-center gap-2"
        data-testid="import-report-secrets"
      >
        <span>{{
          t('studio.api.importReport.secretsUnset.description', {
            count: unsetSecrets.length,
            names: unsetSecrets.join(', '),
          })
        }}</span>
        <Button
          variant="toolbar"
          size="kira"
          shortcut="app.environments"
          data-testid="import-report-open-variables"
          @click="environmentsStore.openEditor()"
          ><CodiconIcon :name="ICON.variables" :size="13" />
          {{ t('studio.api.importReport.openVariables.label') }}</Button
        >
      </div>
    </div>
    <AlertAction>
      <TooltipIconButton
        icon="close"
        :label="t('common.action.dismiss.label')"
        data-testid="import-report-dismiss"
        @click="collectionsStore.dismissReport"
      />
    </AlertAction>
  </Alert>
  <!-- The export path's own strip, independent of the import one above (a session can
       export without ever having imported). -->
  <Alert v-if="collectionsStore.exportWarning" variant="warn" strip data-testid="export-warning">
    <div class="flex min-w-0 flex-col gap-0.5">{{ collectionsStore.exportWarning }}</div>
    <AlertAction>
      <TooltipIconButton
        icon="close"
        :label="t('common.action.dismiss.label')"
        data-testid="export-warning-dismiss"
        @click="collectionsStore.dismissExportWarning"
      />
    </AlertAction>
  </Alert>
  <!-- Every tree mutation's failure shows here; a fire-and-forget `void` call otherwise threw -->
  <!-- uncaught. -->
  <Alert v-if="collectionsStore.error" variant="error" strip data-testid="collections-error">
    <div class="flex min-w-0 flex-col gap-0.5">{{ collectionsStore.error }}</div>
    <AlertAction>
      <TooltipIconButton
        icon="close"
        :label="t('common.action.dismiss.label')"
        data-testid="collections-error-dismiss"
        @click="collectionsStore.dismissError"
      />
    </AlertAction>
  </Alert>
  <!-- Strip for a failed tree List; no dismiss, it clears when a retry or refetch succeeds. -->
  <Alert
    v-if="collectionsStore.treeLoadError"
    variant="error"
    strip
    data-testid="collections-tree-load-error"
  >
    <AlertDescription>{{ collectionsStore.treeLoadError }}</AlertDescription>
  </Alert>
</template>
