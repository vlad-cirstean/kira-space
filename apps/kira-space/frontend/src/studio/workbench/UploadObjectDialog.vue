<script setup lang="ts">
import { contentTypeForFilename } from '@shared/domain/objectStore';
import { decodePath } from '@shared/domain/tree';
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
import { Field, FieldLabel } from '@theme/components/ui/field';
import { Input } from '@theme/components/ui/input';
import { t } from '@theme/i18n';
import { rowMeta } from '@theme/lib/rowVariants';
import { useAsyncAction } from '@workbench/behaviour/asyncAction';
import { formatBytes } from '@workbench/behaviour/format';
import { computed, ref, watch } from 'vue';
import { useTabsStore } from '../../state/tabs';
import { control } from '../bridge/control';
import { useObjectStoreStore } from '../state/objectStore';
import { useStaleDataStore } from '../state/staleData';
import { browseInvalidate } from '../state/viewCommands';

const objectStoreStore = useObjectStoreStore();
const tabsStore = useTabsStore();

// Entry points: the Browse panel's container rows/toolbar and the tree's bucket/prefix menu, driven by state/objectStore.ts's uploadDialogState so project/menus.ts opens it without importing this component or any views/ module.

const chosenFile = ref<{ path: string; name: string; size: number } | null>(null);
const key = ref('');
const contentType = ref('');
const {
  run: runUpload,
  pending: saving,
  error,
  reset,
} = useAsyncAction(async (connectionId: string, file: { path: string }) => {
  const originTab = objectStoreStore.tabId;
  if (originTab && useStaleDataStore().isStale(originTab, originTab, connectionId)) {
    throw new Error(t('studio.common.connectionLost.error'));
  }
  const newPath = await objectStoreStore.uploadObject({
    connectionId,
    containerPath: objectStoreStore.containerPath,
    key: key.value.trim(),
    sourcePath: file.path,
    contentType: contentType.value.trim() || 'application/octet-stream',
    tabId: null,
  });
  browseInvalidate(connectionId, objectStoreStore.containerPath);
  objectStoreStore.closeUploadDialog();
  tabsStore.openKeyValueTab(connectionId, newPath, { newTab: true });
});

// Every ancestor `prefix` segment of the container path, joined, not only the last: a bucket has none, `bucket/prefix:a/prefix:b` joins to `a/b/`. A `pathTail`-only version dropped the ancestry, so a deep upload prefilled a key landing in the wrong place.
// Mirrors s3/catalog.ts's `prefixSegments.join('/') + '/'` on the engine side, so the two agree by construction.
const containerPrefix = computed(() => {
  const { connectionId, containerPath } = objectStoreStore;
  if (!connectionId || containerPath === '') return '';
  const prefixes = decodePath(connectionId, containerPath).segments.filter(
    (s) => s.kind === 'prefix',
  );
  return prefixes.length > 0 ? `${prefixes.map((s) => s.name).join('/')}/` : '';
});

async function chooseFile(): Promise<void> {
  const res = await control.filesChooseOpen();
  if (res.canceled || !res.file) return;
  chosenFile.value = res.file;
  key.value = `${containerPrefix.value}${res.file.name}`;
  contentType.value = contentTypeForFilename(res.file.name);
  reset();
}

function onClose(): void {
  objectStoreStore.closeUploadDialog();
}

async function onUpload(): Promise<void> {
  const connectionId = objectStoreStore.connectionId;
  const file = chosenFile.value;
  if (!connectionId || !file || !key.value.trim()) return;
  await runUpload(connectionId, file);
}

// Reset every time the dialog opens — a stale chosen file from a previous open must never carry
// over to a different bucket/prefix.
watch(
  () => objectStoreStore.open,
  (open) => {
    if (!open) return;
    chosenFile.value = null;
    key.value = '';
    contentType.value = '';
    reset();
  },
);
</script>

<template>
  <Dialog :open="true" @update:open="(v) => !v && onClose()">
    <DialogContent size="md" :dirty="chosenFile !== null" data-testid="upload-dialog">
      <DialogHeader close-testid="upload-close">
        <DialogTitle>{{ t('studio.keyValue.upload.tooltip') }}</DialogTitle>
      </DialogHeader>

      <DialogBody>
        <Button
          variant="dialog"
          size="kira-lg"
          class="self-start"
          data-testid="upload-choose-file"
          @click="chooseFile"
        >
          {{ t('studio.http.body.chooseFile.label') }}
        </Button>
        <div v-if="chosenFile" :class="rowMeta" data-testid="upload-chosen-file">
          {{ chosenFile.name }}
          ({{ formatBytes(chosenFile.size) }})
        </div>

        <template v-if="chosenFile">
          <Field>
            <FieldLabel for="upload-object-key">{{ t('common.field.key.label') }}</FieldLabel>
            <Input
              id="upload-object-key"
              v-model="key"
              class="font-data"
              data-testid="upload-key"
            />
          </Field>

          <Field>
            <FieldLabel for="upload-object-content-type">{{
              t('studio.http.body.contentType.placeholder')
            }}</FieldLabel>
            <Input
              id="upload-object-content-type"
              v-model="contentType"
              class="font-data"
              data-testid="upload-content-type"
            />
          </Field>
        </template>

        <Alert v-if="error" variant="error" data-testid="upload-error">
          <AlertDescription>{{ error }}</AlertDescription>
        </Alert>
      </DialogBody>

      <DialogFooter>
        <Button
          variant="dialog-primary"
          size="kira-lg"
          data-testid="upload-submit"
          :disabled="!chosenFile || !key.trim()"
          :pending="saving"
          @click="onUpload"
        >
          {{ t('studio.upload.submit.label') }}
        </Button>
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>
