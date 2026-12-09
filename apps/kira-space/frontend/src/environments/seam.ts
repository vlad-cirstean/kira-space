import { openActivePanelSearch } from '@workbench/behaviour/panelSearch';
import { useEnvironmentsMatrixStore } from '@workbench/environments/matrixEdits';
import { type EnvironmentsSeam, provideEnvironmentsModule } from '@workbench/environments/module';
import { useModeStore } from '../state/mode';
import { useSettingsStore } from '../state/settings';
import { useTabsStore } from '../state/tabs';
import { visibleWorkspace } from '../state/workspace';
import { useCollectionsStore } from '../studio/api/state/collections';
import { control } from '../studio/bridge/control';
import { useConnectionsStore } from '../studio/state/connections';
import { useTabIncognitoStore } from '../studio/state/tabIncognito';

/** One editor tab per workspace; `ade` has no tab strip, so it opens in the API module. */
function openEditor(collectionId?: string): void {
  if (collectionId) useEnvironmentsMatrixStore().focusCollection(collectionId);
  const mode = useModeStore();
  if (mode.active === 'ade') mode.setMode('api');
  useTabsStore().openTab('environments-editor', null, 'environments', () => ({}), {
    reuse: true,
    workspaceId: visibleWorkspace(),
  });
}

/** Wires the environments module to the app's stores and bridge; once, at startup. */
export function provideEnvironments(): void {
  const seam: EnvironmentsSeam = {
    list: (...args) => control.variablesListEnvironments(...args),
    create: (...args) => control.variablesCreateEnvironment(...args),
    remove: (...args) => control.variablesDeleteEnvironment(...args),
    duplicate: (...args) => control.variablesDuplicateEnvironment(...args),
    reorder: (...args) => control.variablesReorderEnvironments(...args),
    setActive: (...args) => control.variablesSetActiveEnvironment(...args),
    effective: (...args) => control.environmentsEffective(...args),
    variables: (...args) => control.variablesList(...args),
    history: (...args) => control.variablesHistory(...args),
    reveal: (...args) => control.variablesReveal(...args),
    revealHistory: (...args) => control.variablesRevealHistory(...args),
    edit: (...args) => control.apiConfigEditVariables(...args),
    unlock: (...args) => control.apiConfigUnlockVariables(...args),
    configView: (...args) => control.apiConfigView(...args),
    setSecret: (...args) => control.apiConfigSetSecret(...args),
    deleteSecret: (...args) => control.apiConfigDeleteSecret(...args),
    agentAccess: (...args) => control.apiConfigAgentAccess(...args),
    file: (...args) => control.apiConfigFile(...args),
    saveFile: (...args) => control.apiConfigSaveFile(...args),
    form: (...args) => control.apiConfigForm(...args),

    isIncognito: (tabId) => useTabIncognitoStore().isIncognito(tabId),
    secretStorage: () => useConnectionsStore().secretStorage,
    collections: () => useCollectionsStore().collections,
    createCollection: () => void useCollectionsStore().createCollection(),
    findUsages(name) {
      useCollectionsStore().search = `{{${name}}}`;
      openActivePanelSearch();
    },
    agentReviewOn: (cls) => useSettingsStore().dbMcp.execReview.curl?.[cls] ?? false,
    openEditor,
  };
  provideEnvironmentsModule(seam);
}
