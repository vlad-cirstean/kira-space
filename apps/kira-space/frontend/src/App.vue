<script setup lang="ts">
import type { AppMode } from '@shared/domain/mode';
import type { ModuleAction } from '@shared/domain/moduleShortcuts';
// Every converted tooltip site takes its timing from this one provider.
import { TooltipProvider } from '@theme/components/ui/tooltip';
import { t } from '@theme/i18n';
import { useTimeoutFn } from '@vueuse/core';
import { useAgentMessageDefaults } from '@workbench/agent/agentInfo';
import ApprovalsSurface from '@workbench/approvals/ApprovalsSurface.vue';
import { approvalsControlKey } from '@workbench/approvals/approvalsQueries';
import { provideApprovalKinds } from '@workbench/approvals/registry';
import { automationsModuleKey } from '@workbench/automations/module';
import ScheduleConfirmPrompt from '@workbench/automations/schedule/ScheduleConfirmPrompt.vue';
import { openFocusedPanelSearch } from '@workbench/behaviour/panelSearch';
import { TIMING } from '@workbench/behaviour/timing';
import { fireAndForget } from '@workbench/bridge/fireAndForget';
import AppLiveRegion from '@workbench/components/AppLiveRegion.vue';
import ConfirmDialog from '@workbench/components/ConfirmDialog.vue';
import ContextMenu from '@workbench/components/ContextMenu.vue';
import CornerStack from '@workbench/components/CornerStack.vue';
import UpdateDialog from '@workbench/components/UpdateDialog.vue';
import WorkbenchTitleBar from '@workbench/components/WorkbenchTitleBar.vue';
import { workbenchHostKey } from '@workbench/host';
import { llmPromptsControlKey } from '@workbench/llmPrompts/queries';
import PromptHost from '@workbench/prompts/PromptHost.vue';
import PromptsToast from '@workbench/prompts/PromptsToast.vue';
import { promptsControlKey } from '@workbench/prompts/promptsQueries';
import QuitPrompt from '@workbench/prompts/QuitPrompt.vue';
import StopWorkPrompt from '@workbench/prompts/StopWorkPrompt.vue';
import UpdatePrompt from '@workbench/prompts/UpdatePrompt.vue';
import CommandPalette from '@workbench/shortcuts/CommandPalette.vue';
import { runCommand } from '@workbench/shortcuts/commands';
import { providePaletteCommands, usePaletteStore } from '@workbench/shortcuts/palette';
import { appUpdateStoreKey } from '@workbench/state/createAppUpdateStore';
import { computed, defineAsyncComponent, markRaw, onMounted, onUnmounted, provide } from 'vue';
import appIcon from '../../build/appicon-xmas.icon/Assets/kira_icon_vector.svg';
import { spaceApprovalKinds } from './ade/v2/request/kinds';
import AdeHandoverPrompt from './ade/v2/stage/AdeHandoverPrompt.vue';
import { useAdeAgentsUiStore } from './ade/v2/state/adeAgentsUi';
import { useAdeFilesWindowStore } from './ade/v2/state/adeFilesWindow';
import { useAdeReviewWindowStore } from './ade/v2/state/adeReviewWindow';
import { useAdeWorkflowsUiStore } from './ade/v2/state/adeWorkflowsUi';
import { control } from './bridge/control';
import { useCaptureWindowStore } from './capture/state';
import ConfigSyncToast from './configsync/ConfigSyncToast.vue';
import HostStateIndicator from './hosts/HostStateIndicator.vue';
import PreparedTabsHost from './prepared/PreparedTabsHost.vue';
import SessionRestoreHost from './restore/SessionRestoreHost.vue';
import { appPaletteCommands, closeTab, nextTab, prevTab } from './shortcuts/appCommands';
import { runModuleAction } from './shortcuts/moduleActions';
import { useAppUpdateStore } from './state/appUpdate';
import { useConfigSyncWindowStore } from './state/configSyncWindow';
import { useKeepAwakeStore } from './state/keepAwake';
import { useLayoutStore } from './state/layout';
import { useModeStore } from './state/mode';
import { useOpenedFilesWindowStore } from './state/openedFilesWindow';
import { useSettingsStore } from './state/settings';
import ApiDialogs from './studio/api/ApiDialogs.vue';
import { useCollectionsStore } from './studio/api/state/collections';
import { openApiRequestTab } from './studio/api/tabs';
import { studioApprovalKinds } from './studio/approvals/kinds';
import { control as studioControl } from './studio/bridge/control';
import MaskingReviewPrompt from './studio/project/MaskingReviewPrompt.vue';
import { useProofWindowStore } from './studio/proof/state';
import { useConnectionDialogStore } from './studio/state/connectionDialogs';
import { useDatagripImportStore } from './studio/state/datagripImport';
import { useObjectStoreStore } from './studio/state/objectStore';
import { useUnsavedClose } from './views/repo/useUnsavedClose';
import { createAutomationsModule } from './workbench/automationsModule';
import { createWorkbenchHost } from './workbench/host';
import { CONNECTION_PANEL_MODES, MODE_ORDER, MODES } from './workbench/modes';
import WorkbenchShell from './workbench/WorkbenchShell.vue';

// Windows and dialogs the first paint never shows load on first use; the review and files
// windows are warmed after boot so their first open stays instant.
const loadReviewWindow = () => import('./ade/v2/review/AdeReviewWindow.vue');
const loadFilesWindow = () => import('./ade/v2/files/AdeTaskFilesWindow.vue');
const AdeTaskFilesWindow = defineAsyncComponent(loadFilesWindow);
const AdeReviewWindow = defineAsyncComponent(loadReviewWindow);
const CaptureWindow = defineAsyncComponent(() => import('./capture/CaptureWindow.vue'));
const ConfigSyncReviewWindow = defineAsyncComponent(
  () => import('./configsync/ConfigSyncReviewWindow.vue'),
);
const OpenedFilesWindow = defineAsyncComponent(() => import('./openedfiles/OpenedFilesWindow.vue'));
const ProofWindow = defineAsyncComponent(() => import('./studio/proof/ProofWindow.vue'));
const NewConnectionDialog = defineAsyncComponent(
  () => import('./studio/project/NewConnectionDialog.vue'),
);
const ConnectionFileDialog = defineAsyncComponent(
  () => import('./studio/project/ConnectionFileDialog.vue'),
);
const DataGripImportDialog = defineAsyncComponent(
  () => import('./studio/project/DataGripImportDialog.vue'),
);
const UploadObjectDialog = defineAsyncComponent(
  () => import('./studio/workbench/UploadObjectDialog.vue'),
);
const SettingsDialog = defineAsyncComponent(() => import('./workbench/SettingsDialog.vue'));
const GitCredentialDialog = defineAsyncComponent(
  () => import('./workbench/GitCredentialDialog.vue'),
);
const MobilePairingDialog = defineAsyncComponent(
  () => import('./workbench/MobilePairingDialog.vue'),
);

// Provided once for the workbench shell components to inject via host.ts.
provide(workbenchHostKey, createWorkbenchHost());
provide(automationsModuleKey, createAutomationsModule());
provide(promptsControlKey, control);
provide(approvalsControlKey, control);
provideApprovalKinds({ ...spaceApprovalKinds(), ...studioApprovalKinds() });
provide(llmPromptsControlKey, control);

// Always-mounted root dialogs; a credential prompt must appear with nothing else open.
const layoutStore = useLayoutStore();
const settingsStore = useSettingsStore();
useAgentMessageDefaults(() => settingsStore.agent.provider, control);
const modeStore = useModeStore();
const keepAwakeStore = useKeepAwakeStore();
const paletteStore = usePaletteStore();
const appUpdateStore = useAppUpdateStore();
provide(appUpdateStoreKey, appUpdateStore);
// Drafts in file views hold this window's close and join the quit prompt.
useUnsavedClose();
const promptKinds = {
  schedule: markRaw(ScheduleConfirmPrompt),
  'git-credential': markRaw(GitCredentialDialog),
  'mobile-pairing': markRaw(MobilePairingDialog),
  update: markRaw(UpdatePrompt),
  quit: markRaw(QuitPrompt),
  'stop-work': markRaw(StopWorkPrompt),
  handover: markRaw(AdeHandoverPrompt),
  masking: markRaw(MaskingReviewPrompt),
};
const reviewWindow = useAdeReviewWindowStore();
const filesWindow = useAdeFilesWindowStore();
const capture = useCaptureWindowStore();
const openedFilesWindow = useOpenedFilesWindowStore();
const configSyncWindow = useConfigSyncWindowStore();
const proofWindow = useProofWindowStore();
const connectionDialogStore = useConnectionDialogStore();
const datagripImportStore = useDatagripImportStore();
const objectStoreStore = useObjectStoreStore();
const collectionsStore = useCollectionsStore();

// Review, task Files, capture, opened-files and proof windows have no project or operations panel.
const mainWindow = (): boolean =>
  !reviewWindow.target &&
  !filesWindow.taskId &&
  !capture.item &&
  !openedFilesWindow.active &&
  !configSyncWindow.active &&
  !proofWindow.active;
providePaletteCommands(appPaletteCommands(mainWindow));
const panelLabel = computed(() =>
  CONNECTION_PANEL_MODES.has(modeStore.active)
    ? t('common.module.connections.label')
    : t('common.module.repositories.label'),
);

let unsubscribe: Array<() => void> = [];

// Global module chords: one menu accelerator each, the active module picks the effect.
function moduleActionSubscriptions(): Array<() => void> {
  const on = (subscribe: (cb: () => void) => () => void, action: ModuleAction) =>
    subscribe(() => {
      if (mainWindow()) runModuleAction(action);
    });
  return [
    on(control.onNew, 'app.new'),
    on(control.onNewAlternate, 'app.newAlternate'),
    on(control.onImport, 'app.import'),
    on(control.onApiEnvironments, 'app.environments'),
  ];
}

const warmWindows = useTimeoutFn(
  () => {
    void loadReviewWindow();
    void loadFilesWindow();
  },
  TIMING.windowWarm,
  { immediate: false },
);
onMounted(() => {
  if (mainWindow()) warmWindows.start();
  unsubscribe = [
    control.onCheckForUpdates(() => void appUpdateStore.checkForUpdates()),
    control.onOpenSettings(() => {
      settingsStore.settingsOpen = true;
    }),
    // A review window has no project panel; the shared layout would move the main window's panels.
    control.onToggleProjectPanel(() => {
      if (mainWindow()) layoutStore.toggleProjectPanel();
    }),
    control.onToggleOperationsPanel(() => {
      if (reviewWindow.target) reviewWindow.toggleAgentPanel();
      else if (mainWindow()) layoutStore.toggleOperationsPanel();
    }),
    control.onTabNext(nextTab),
    control.onTabPrev(prevTab),
    control.onTabClose(closeTab),
    control.onCommandPalette(paletteStore.togglePalette),
    control.onViewFind(() => {
      if (!openFocusedPanelSearch()) runCommand('view.find');
    }),
    ...moduleActionSubscriptions(),
    studioControl.onNewConnection(() => connectionDialogStore.openNew()),
    studioControl.onNewRequest(() => {
      modeStore.setMode('api');
      openApiRequestTab();
    }),
    studioControl.onImportPostman(() => {
      modeStore.setMode('api');
      void collectionsStore.importPostman();
    }),
    studioControl.onImportDataGrip(() => {
      modeStore.setMode('studio');
      void datagripImportStore.pickAndScanDataGripProject();
    }),
    studioControl.onViewRefresh(() => runCommand('view.refresh')),
    studioControl.onViewRun(() => runCommand('view.run')),
    studioControl.onViewRunAll(() => runCommand('view.runAll')),
    studioControl.onViewFormat(() => runCommand('view.format')),
  ];
});

onUnmounted(() => {
  for (const off of unsubscribe) off();
});

// Leaving Agents unmounts the config editors: confirm before dropping unsaved edits.
async function beforeModeChange(mode: AppMode): Promise<boolean> {
  if (modeStore.active === 'ade' && mode !== 'ade') {
    return (await useAdeWorkflowsUiStore().leave()) && (await useAdeAgentsUiStore().leave());
  }
  return true;
}

// The title bar has no toast channel: a rejection is logged, not surfaced.
function onNewWindow(): void {
  fireAndForget(control.windowsOpenNew(), 'window');
}

function onToggleKeepAwake(): void {
  fireAndForget(keepAwakeStore.setKeepAwakeManual(!keepAwakeStore.status.manual), 'keepAwake');
}
</script>

<template>
  <!-- disable-hoverable-content matches the app's pointer-events: none tooltip. -->
  <TooltipProvider>
    <CaptureWindow v-if="capture.item" />
    <AdeReviewWindow v-else-if="reviewWindow.target" :key="reviewWindow.epoch" />
    <AdeTaskFilesWindow v-else-if="filesWindow.taskId" />
    <OpenedFilesWindow v-else-if="openedFilesWindow.active" />
    <ConfigSyncReviewWindow v-else-if="configSyncWindow.active" />
    <ProofWindow v-else-if="proofWindow.active" />
    <div v-else class="h-full flex flex-col">
      <WorkbenchTitleBar
        :order="MODE_ORDER"
        :modes="MODES"
        :active="modeStore.active"
        :app-title="t('common.product.kiraSpace.label')"
        :app-icon="appIcon"
        :panel-label="panelLabel"
        :project-visible="layoutStore.panel.project.visible"
        :operations-visible="layoutStore.panel.operations.visible"
        :keep-awake="keepAwakeStore.status"
        :before-mode-change="beforeModeChange"
        @select="modeStore.setMode"
        @toggle-project="layoutStore.toggleProjectPanel"
        @toggle-operations="layoutStore.toggleOperationsPanel"
        @open-settings="settingsStore.settingsOpen = true"
        @toggle-keep-awake="onToggleKeepAwake"
        @new-window="onNewWindow"
      >
        <template #status>
          <HostStateIndicator />
        </template>
        <template #settings>
          <SettingsDialog
            v-if="settingsStore.settingsOpen"
            @close="settingsStore.settingsOpen = false"
          />
        </template>
      </WorkbenchTitleBar>
      <WorkbenchShell />
    </div>
    <NewConnectionDialog v-if="connectionDialogStore.newOpen" />
    <ConnectionFileDialog v-if="connectionDialogStore.file !== null" />
    <DataGripImportDialog v-if="datagripImportStore.open" />
    <ApiDialogs />
    <UploadObjectDialog v-if="objectStoreStore.open" />
    <PromptHost :kinds="promptKinds" />
    <PreparedTabsHost />
    <CornerStack>
      <ApprovalsSurface />
      <PromptsToast />
      <ConfigSyncToast v-if="mainWindow()" />
    </CornerStack>
    <SessionRestoreHost v-if="mainWindow()" />
    <ConfirmDialog />
    <AppLiveRegion />
    <UpdateDialog v-if="appUpdateStore.dialogOpen" :store="appUpdateStore" />
    <ContextMenu />
    <CommandPalette
      :placeholder="t('space.shortcuts.palette.placeholder')"
      :empty-label="t('space.shortcuts.palette.empty')"
    />
  </TooltipProvider>
</template>
