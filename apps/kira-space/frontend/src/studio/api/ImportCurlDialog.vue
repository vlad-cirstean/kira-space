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

// Plain <textarea>, not an editor: no grammar to highlight. Warnings show before Import, so "-k was
// ignored" is fixable while the paste is in view.
const text = ref(importCurlStore.seed);
importCurlStore.seed = '';

// Preview reads a debounced copy (TIMING.preview): re-lexing a big curl body per keystroke is
// wasteful. No external-open reset, so refDebounced fits.
const debouncedText = refDebounced(text, TIMING.preview);

const preview = computed(() => importCurlStore.previewCurl(debouncedText.value));

function onImport(): void {
  importCurlStore.submitImportCurl(text.value);
}

const curlExample = t('studio.api.importCurl.example', { json: '{"id": 1}' });

function close(): void {
  importCurlStore.closeImportCurlDialog();
}

// reka-ui's Dialog auto-focuses nothing.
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
          <!-- The same `warn` variant + `<li :data-kind>` shape ImportReportStrip.vue established —
             shown live, before Import is pressed, rather than as a post-hoc report. -->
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
