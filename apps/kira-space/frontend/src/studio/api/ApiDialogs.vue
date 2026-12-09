<script setup lang="ts">
// Module front door: one component holding the dialogs, so App.vue sees one component. Each
// guards itself on its own store `open` flag.
import EnvironmentFileEditor from '@workbench/environments/EnvironmentFileEditor.vue';
import { useEnvironmentFileEditorStore } from '@workbench/environments/fileEditor';
import CopyAsCurlDialog from './CopyAsCurlDialog.vue';
import DynamicValuesDialog from './DynamicValuesDialog.vue';
import EditRawRequestDialog from './EditRawRequestDialog.vue';
import ImportCurlDialog from './ImportCurlDialog.vue';
import SaveRequestDialog from './SaveRequestDialog.vue';
import { useCopyAsCurlStore, useImportCurlStore } from './state/curl';
import { useDynamicValuesStore } from './state/dynamicValues';
import { useEditRawStore } from './state/raw';
import { useSaveRequestDialogStore } from './state/saveRequestDialog';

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
