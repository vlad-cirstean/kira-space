<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import TextTooltip from '@theme/components/TextTooltip.vue';
import TooltipIconButton from '@theme/components/TooltipIconButton.vue';
import { Button } from '@theme/components/ui/button';
import { t } from '@theme/i18n';
import { formatBytes } from '@workbench/behaviour/format';
import { computed } from 'vue';
import type { HttpRequestTabRecord } from '../../../state/tabDomain';
import { patchHttpRequestTabState } from '../../api/tabs';
import { chooseBodyFile } from './files';

// The binary (Postman `file`) body: one whole local file sent as the request body. Choose file / name (size) / Clear over state.binaryFile, as FormDataTable's file row.
const props = defineProps<{ tab: HttpRequestTabRecord }>();

// An imported `--data-binary @path` has no size (the renderer never reads bytes): `size: 0` means unknown, and formatBytes(0) would print a misleading "(0 B)", so the parenthetical is omitted.
const caption = computed(() => {
  const file = props.tab.state.binaryFile;
  if (!file) return '';
  return file.size > 0 ? `${file.name} (${formatBytes(file.size)})` : file.name;
});

async function onChooseFile(): Promise<void> {
  const file = await chooseBodyFile(t('studio.http.body.chooseFile.label'));
  if (!file) return;
  patchHttpRequestTabState(props.tab.id, { binaryFile: file });
}

function onClearFile(): void {
  patchHttpRequestTabState(props.tab.id, { binaryFile: null });
}
</script>

<template>
  <div class="flex items-center gap-1 p-1.5">
    <Button
      variant="toolbar"
      size="kira"
      data-testid="http-binary-choose-file"
      @click="onChooseFile"
      ><CodiconIcon name="folder-opened" :size="13" />
      {{ t('studio.http.body.chooseFile.label') }}
    </Button>
    <template v-if="tab.state.binaryFile">
      <TextTooltip :text="tab.state.binaryFile.path">
        <span
          class="text-kira-sm text-muted-foreground p-0"
          data-testid="http-binary-file-caption"
          >{{
            caption
          }}</span
        >
      </TextTooltip>
      <TooltipIconButton
        icon="close"
        :label="t('common.action.clear.label')"
        data-testid="http-binary-clear-file"
        @click="onClearFile"
      />
    </template>
  </div>
</template>
