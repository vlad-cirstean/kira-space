<script setup lang="ts">
import { moduleShortcut } from '@shared/domain/moduleShortcuts';
import EmptyState from '@theme/components/EmptyState.vue';
import SearchField from '@theme/components/SearchField.vue';
import SectionHeading from '@theme/components/SectionHeading.vue';
import TooltipIconButton from '@theme/components/TooltipIconButton.vue';
import { t } from '@theme/i18n';
import { ICON } from '@theme/icons';
import { usePanelHeaderSearch } from '@workbench/behaviour/panelSearch';
import PanelBar from '@workbench/components/PanelBar.vue';
import PanelHeader from '@workbench/components/PanelHeader.vue';
import { registerCommand } from '@workbench/shortcuts/commands';
import { computed, onMounted, onUnmounted, ref, useTemplateRef } from 'vue';
import ApiConfigProblems from './ApiConfigProblems.vue';
import CollectionsTree from './CollectionsTree.vue';
import ImportReportStrip from './ImportReportStrip.vue';
import { useCollectionsStore } from './state/collections';
import { useImportCurlStore } from './state/curl';
import { useDynamicValuesStore } from './state/dynamicValues';
import { useVariablesStore } from './state/variables';
import { openApiRequestTab } from './tabs';

const dynamicValuesStore = useDynamicValuesStore();
const collectionsStore = useCollectionsStore();
const importCurlStore = useImportCurlStore();
const variablesStore = useVariablesStore();

// A real tree mounted through the panel-shell geometry of ProjectPanel.vue; the header's `new-request` testid is the one front door (tests/ui/api-ui-consistency.spec.ts asserts the empty-state duplicates do not exist).
// `empty` means no collections only (this panel shows collections alone) and gates the search box.
const empty = computed(() => collectionsStore.collections.length === 0);

// useCollectionsStore's app-lifetime query observer fetches the tree on store creation, so nothing triggers on mount; PanelShell renders #body once `empty` reads false, following the query's data.

// Runtime-only collapse state for the two categories (a panel section is not worth a storage round trip, as ConsoleViewRuntime). Collections starts expanded; Environments starts collapsed.
const collectionsExpanded = ref(true);
function onSearch(value: string): void {
  collectionsStore.search = value;
}

// PanelShell's own header/search-reveal/type-ahead-redirect logic, via the
// shared usePanelHeaderSearch composable rather than an inline copy.
const rootEl = useTemplateRef<HTMLElement>('rootEl');
const { showSearch, toggleSearch } = usePanelHeaderSearch(rootEl, {
  stateKey: 'api:panel',
  searchable: () => !empty.value,
  getSearch: () => collectionsStore.search,
  setSearch: onSearch,
});

function onNewCollection(): void {
  void collectionsStore.createCollection();
}

function onEnvironments(): void {
  variablesStore.openEnvironments();
}

function onDynamicValues(): void {
  dynamicValuesStore.openDynamicValuesDialog();
}

function onImportCurl(): void {
  importCurlStore.openImportCurlDialog();
}

// Palette entries Dynamic values… and Import from curl…, which have no visible control; registered by the panel (mounted for all of Api mode) since none is tab-scoped.
let unregisterCommands: Array<() => void> = [];
onMounted(() => {
  unregisterCommands = [
    registerCommand('api.dynamicValues', onDynamicValues),
    registerCommand('api.importCurl', onImportCurl),
  ];
});
onUnmounted(() => {
  for (const off of unregisterCommands) off();
});
</script>

<template>
  <!-- PanelShell inlined (no library counterpart). -->
  <div ref="rootEl" class="flex h-full min-h-0 flex-col">
    <PanelHeader>
      {{ t('studio.api.collections.title') }}
      <template #actions>
        <TooltipIconButton
          :icon="ICON.search"
          :label="
            showSearch ? t('common.action.hideSearch.label') : t('common.action.search.label')
          "
          :aria-label="t('common.action.search.label')"
          :pressed="showSearch"
          shortcut="panel.find"
          data-testid="toggle-search"
          @click="toggleSearch"
        />
        <TooltipIconButton
          :icon="ICON.add"
          :label="t('studio.api.common.newRequest.label')"
          :shortcut="moduleShortcut('api', 'app.new')"
          data-testid="new-request"
          @click="openApiRequestTab"
        />
        <TooltipIconButton
          :icon="ICON.newCollection"
          :label="t('common.newCollection.label')"
          data-testid="new-collection"
          @click="onNewCollection"
        />
        <!-- Postman import is in the menu bar and the command palette; collectionsState.busy gates re-entry in importPostman().
           Environments dialog entry point: environments exist independently of collections, so it lives in the header, not the tree. -->
        <TooltipIconButton
          :icon="ICON.environments"
          :label="t('studio.api.common.environments.label')"
          :shortcut="moduleShortcut('api', 'api.environments')"
          data-testid="api-environments"
          @click="onEnvironments"
        />
      </template>
    </PanelHeader>
    <template v-if="!empty">
      <PanelBar v-if="showSearch" data-testid="collections-search-group">
        <SearchField
          :model-value="collectionsStore.search"
          data-testid="tree-search"
          @update:model-value="onSearch"
        />
      </PanelBar>
      <div class="min-h-0 flex-1">
        <div class="flex h-full min-h-0 flex-col">
          <ImportReportStrip />
          <!-- Collections category: flex 1 always, so its collapse (rarer than environments', which starts collapsed) never fights the environments category's 40% cap. -->
          <div class="flex flex-1 min-h-0 flex-col" :class="{ collapsed: !collectionsExpanded }">
            <SectionHeading
              :label="t('studio.api.collections.title')"
              collapsible
              :expanded="collectionsExpanded"
              data-testid="collections-category-toggle"
              @toggle="collectionsExpanded = !collectionsExpanded"
            />
            <CollectionsTree v-if="collectionsExpanded" class="flex-1 min-h-0" />
          </div>
        </div>
      </div>
      <ApiConfigProblems />
    </template>
    <div v-else class="flex min-h-0 flex-1 flex-col">
      <ImportReportStrip />
      <EmptyState
        fill
        data-testid="collections-empty"
        icon="folder-library"
        :title="t('studio.api.collections.empty')"
        :description="t('studio.api.collections.emptyHint')"
      />
      <ApiConfigProblems />
    </div>
  </div>
</template>
