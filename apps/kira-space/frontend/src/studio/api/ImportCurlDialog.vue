<script setup lang="ts">
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { Button } from '@theme/components/ui/button';
import {
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@theme/components/ui/dialog';
import { FieldDescription } from '@theme/components/ui/field';
import { Textarea } from '@theme/components/ui/textarea';
import { t } from '@theme/i18n';
import { refDebounced } from '@vueuse/core';
import { useFocusOnMount } from '@workbench/behaviour/focus';
import { TIMING } from '@workbench/behaviour/timing';
import { computed, ref, useTemplateRef } from 'vue';
import { useImportCurlStore } from './state/curl';

const importCurlStore = useImportCurlStore();

// Paste, live preview, live warnings, Import. A plain <textarea>, not an editor: no grammar to highlight, and the bundle argument applies. Everything below recomputes on every input (parseCurl is pure and synchronous).
// Warnings show before Import is pressed, unlike ImportReportStrip's post-hoc report: a short curl paste is right there, so "-k was ignored" is best said beside it while it can be edited.
const text = ref('');

// Re-lexing a large pasted curl command (a big JSON body) on every keystroke for a one-line summary is wasteful: the textarea `text` stays bound immediately and the preview reads a debounced copy (TIMING.preview, shared with other parse previews).
// Unlike EditRawRequestDialog.vue there is no external-open reset to preserve, so refDebounced fits directly.
const debouncedText = refDebounced(text, TIMING.preview);

const preview = computed(() => importCurlStore.previewCurl(debouncedText.value));

function onImport(): void {
  importCurlStore.submitImportCurl(text.value);
}

const curlExample = t('studio.api.importCurl.example', { json: '{"id": 1}' });

function close(): void {
  importCurlStore.closeImportCurlDialog();
}

// reka-ui's Dialog, unlike KuiDialog, auto-focuses nothing on its own.
const curlEl = useTemplateRef<HTMLElement>('curlEl');
useFocusOnMount(curlEl);
</script>

<template>
  <Dialog :open="true" @update:open="(v) => !v && close()">
    <DialogContent size="lg" :dirty="text.trim() !== ''" data-testid="import-curl-dialog">
      <DialogHeader close-testid="import-curl-dialog-close">
        <DialogTitle>{{ t('studio.api.importCurl.title') }}</DialogTitle>
      </DialogHeader>
      <DialogBody>
        <Textarea
          :aria-label="t('common.field.command.label')"
          class="min-h-32 max-h-90 resize-y font-data"
          ref="curlEl"
          v-model="text"
          :placeholder="curlExample"
          data-testid="import-curl-textarea"
        />

        <Alert v-if="preview.error" variant="error" data-testid="import-curl-error">
          <AlertDescription>{{ preview.error }}</AlertDescription>
        </Alert>
        <template v-else-if="text.trim() !== ''">
          <FieldDescription data-testid="import-curl-summary">{{
            preview.summary
          }}</FieldDescription>
          <!-- The same `warn` variant + `<li :data-kind>` shape ImportReportStrip.vue
             established — shown live, before Import is pressed, rather than as a post-hoc report. -->
          <Alert
            v-if="preview.warnings.length > 0"
            variant="warn"
            data-testid="import-curl-warnings"
          >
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
          data-testid="import-curl-submit"
          :disabled="text.trim() === '' || preview.error !== null"
          @click="onImport"
        >
          {{ t('common.import.label') }}
        </Button>
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>
