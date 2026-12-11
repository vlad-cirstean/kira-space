<script setup lang="ts">
// Module front door: one component holding the dialogs, so App.vue sees one component. Each
// guards itself on its own store `open` flag.
import EnvironmentFileEditor from '@workbench/environments/EnvironmentFileEditor.vue';
import { useEnvironmentFileEditorStore } from '@workbench/environments/fileEditor';
import { defineAsyncComponent } from 'vue';
import { useCopyAsCurlStore, useImportCurlStore } from './state/curl';
import { useDynamicValuesStore } from './state/dynamicValues';
import { useEditRawStore } from './state/raw';
import { useSaveRequestDialogStore } from './state/saveRequestDialog';

const CopyAsCurlDialog = defineAsyncComponent(() => import('./CopyAsCurlDialog.vue'));
const DynamicValuesDialog = defineAsyncComponent(() => import('./DynamicValuesDialog.vue'));
const EditRawRequestDialog = defineAsyncComponent(() => import('./EditRawRequestDialog.vue'));
const ImportCurlDialog = defineAsyncComponent(() => import('./ImportCurlDialog.vue'));
const SaveRequestDialog = defineAsyncComponent(() => import('./SaveRequestDialog.vue'));

const fileEditorStore = useEnvironmentFileEditorStore();
const dynamicValuesStore = useDynamicValuesStore();
const editRawStore = useEditRawStore();
const saveRequestDialogStore = useSaveRequestDialogStore();
const importCurlStore = useImportCurlStore();
const copyAsCurlStore = useCopyAsCurlStore();
</script>

<template>
  <SaveRequestDialog v-if="saveRequestDialogStore.open" />
  <EnvironmentFileEditor v-if="fileEditorStore.file !== null" />
  <DynamicValuesDialog v-if="dynamicValuesStore.open" />
  <ImportCurlDialog v-if="importCurlStore.open" />
  <CopyAsCurlDialog v-if="copyAsCurlStore.open" />
  <EditRawRequestDialog v-if="editRawStore.open" />
</template>
