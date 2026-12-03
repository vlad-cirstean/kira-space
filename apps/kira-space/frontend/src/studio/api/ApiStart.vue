<script setup lang="ts">
import { moduleShortcut } from '@shared/domain/moduleShortcuts';
import CodiconIcon from '@theme/CodiconIcon.vue';
import TextTooltip from '@theme/components/TextTooltip.vue';
import { Button } from '@theme/components/ui/button';
import { t } from '@theme/i18n';
import { ICON } from '@theme/icons';
import ModuleStart from '@workbench/components/ModuleStart.vue';
import { useCollectionsStore } from './state/collections';
import { useImportCurlStore } from './state/curl';
import { openApiRequestTab, openGrpcRequestTab } from './tabs';

const collectionsStore = useCollectionsStore();
const importCurlStore = useImportCurlStore();

// Front door, StudioStart.vue's first-run shape (mark, title, one line of copy, one dialog-primary button), same `api/` to `state/` edge as CollectionsPanel.vue's New request.
// Secondary action beside it: importing a collection is the other first-run need. `new-request-start` testid stays: two specs click it.
function onImport(): void {
  void collectionsStore.importPostman();
}

// Third front-door button: pasting a curl command is the other common way to arrive with a request.
function onImportCurl(): void {
  importCurlStore.openImportCurlDialog();
}
</script>

<template>
  <ModuleStart
    icon="globe"
    :title="t('studio.api.start.empty')"
    :description="t('studio.api.start.emptyHint')"
    data-testid="api-start"
  >
    <TextTooltip
      :text="t('studio.api.common.newRequest.label')"
      :shortcut="moduleShortcut('api', 'app.new')"
    >
      <Button
        variant="dialog-primary"
        size="kira-lg"
        data-testid="new-request-start"
        @click="openApiRequestTab"
      >
        <CodiconIcon :name="ICON.add" :size="13" />
        {{ t('studio.api.common.newRequest.label') }}
      </Button>
    </TextTooltip>
    <template #secondary>
      <TextTooltip
        :text="t('shared.grpc.newRequest.title')"
        :shortcut="moduleShortcut('api', 'app.newAlternate')"
      >
        <Button
          variant="dialog"
          size="kira-lg"
          data-testid="new-grpc-request-start"
          @click="openGrpcRequestTab"
        >
          <CodiconIcon name="symbol-interface" :size="13" />
          {{ t('shared.grpc.newRequest.title') }}
        </Button>
      </TextTooltip>
      <TextTooltip
        :text="t('studio.api.common.importCollection.label')"
        :shortcut="moduleShortcut('api', 'app.import')"
      >
        <Button
          variant="dialog"
          size="kira-lg"
          data-testid="import-collection-start"
          @click="onImport"
        >
          <CodiconIcon name="cloud-download" :size="13" />
          {{ t('studio.api.common.importCollection.label') }}
        </Button>
      </TextTooltip>
      <Button variant="dialog" size="kira-lg" data-testid="import-curl-start" @click="onImportCurl">
        <CodiconIcon name="terminal" :size="13" />
        {{ t('studio.api.common.importCurl.label') }}
      </Button>
    </template>
  </ModuleStart>
</template>
