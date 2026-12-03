<script setup lang="ts">
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { Button } from '@theme/components/ui/button';
import {
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@theme/components/ui/dialog';
import { t } from '@theme/i18n';
import CatalogText from '@theme/i18n/CatalogText.vue';
import { paneFrame } from '@theme/lib/frames';
import { useDebounceFn } from '@vueuse/core';
import { TIMING } from '@workbench/behaviour/timing';
import { computed, onBeforeUnmount, ref, watch } from 'vue';
import MonacoHost from '../editor/MonacoHost.vue';
import { useEditRawStore } from './state/raw';

const editRawStore = useEditRawStore();

// A raw HTTP/1.1 text buffer the user hand-edits, parsed back into the structured model on Apply; never a second send path (there is one, taking tab state). Editable MonacoHost (as RequestBodyPane.vue's `:readonly="false"`), not a textarea: a raw request is multi-line and benefits from line numbers.
const text = ref('');

// Re-parsing the whole buffer on every keystroke just for a preview is wasteful (the class ImportCurlDialog.vue fixed, worse here since the buffer is the full generated request): the editor `text` stays bound immediately, the preview reads a debounced copy (TIMING.preview).
// useDebounceFn over refDebounced(text): an external open must write debouncedText immediately (below), as project/SchemaDialog.vue.
const debouncedText = ref('');
const setDebouncedText = useDebounceFn((value: string) => {
  debouncedText.value = value;
}, TIMING.preview);
onBeforeUnmount(() => setDebouncedText.cancel());

watch(
  () => editRawStore.open,
  (open) => {
    if (!open) return;
    text.value = editRawStore.initialText;
    setDebouncedText.cancel();
    debouncedText.value = editRawStore.initialText;
  },
  { immediate: true },
);
watch(text, (value) => {
  void setDebouncedText(value);
});

const preview = computed(() => editRawStore.previewRaw(debouncedText.value));

// Built in script, not the template: a literal '{{variables}}' in a template mustache would be misread by the Vue compiler as the interpolation's closing '}}' (CopyAsCurlDialog.vue's dynamicNote hit the same parse error).
const hint = t('studio.api.editRaw.hint', { variables: '{{variables}}' });

const dirty = computed(() => text.value !== editRawStore.initialText);

function onDocChange(value: string): void {
  text.value = value;
}

function onApply(): void {
  editRawStore.applyEditRaw(text.value);
}

function close(): void {
  editRawStore.closeEditRawDialog();
}
</script>

<template>
  <Dialog :open="true" @update:open="(v) => !v && close()">
    <DialogContent size="xl" :dirty="dirty" data-testid="edit-raw-dialog">
      <DialogHeader close-testid="edit-raw-dialog-close">
        <DialogTitle>{{ t('studio.api.editRaw.title') }}</DialogTitle>
        <DialogDescription data-testid="edit-raw-hint">{{ hint }}</DialogDescription>
      </DialogHeader>
      <DialogBody>
        <div :class="[paneFrame, 'h-80']">
          <MonacoHost
            :doc="text"
            language="plain"
            data-testid="edit-raw-textarea"
            @update:doc="onDocChange"
          />
        </div>

        <Alert v-if="preview.error" variant="error" data-testid="edit-raw-error">
          <AlertDescription>{{ preview.error }}</AlertDescription>
        </Alert>
        <template v-else>
          <Alert v-if="preview.modeChanged" variant="warn" data-testid="edit-raw-mode-changed">
            <AlertDescription>
              <CatalogText k="studio.api.editRaw.modeChanged.body">
                <template #from><strong>{{ preview.modeChanged.from }}</strong></template>
                <template #to><strong>{{ preview.modeChanged.to }}</strong></template>
              </CatalogText>
            </AlertDescription>
          </Alert>
          <Alert v-if="preview.warnings.length > 0" variant="warn" data-testid="edit-raw-warnings">
            <AlertDescription>
              <ul class="m-0 flex flex-col gap-0.5 pl-2">
                <li v-for="(warning, i) in preview.warnings" :key="i" :data-kind="warning.kind">
                  {{ t(warning.detail.key, warning.detail.params) }}
                </li>
              </ul>
            </AlertDescription>
          </Alert>
        </template>
      </DialogBody>

      <DialogFooter>
        <Button
          variant="dialog-primary"
          size="kira-lg"
          data-testid="edit-raw-apply"
          :disabled="preview.error !== null"
          @click="onApply"
        >
          {{ t('common.action.apply.label') }}
        </Button>
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>
