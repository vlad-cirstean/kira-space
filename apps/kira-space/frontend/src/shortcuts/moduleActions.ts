import type { AppMode } from '@shared/domain/mode';
import type { MappedModule, MODULE_SHORTCUTS, ModuleAction } from '@shared/domain/moduleShortcuts';
import { useNewScriptRequestStore } from '@workbench/automations/newScriptRequest';
import { useEnvironmentsStore } from '@workbench/environments/store';
import { useAdeAddUiStore } from '../ade/v2/state/adeAddUi';
import { useLayoutStore } from '../state/layout';
import { useModeStore } from '../state/mode';
import { openActiveRepoTerminal } from '../state/repoTabs';
import { useCollectionsStore } from '../studio/api/state/collections';
import { openApiRequestTab, openGrpcRequestTab } from '../studio/api/tabs';
import { useConnectionDialogStore } from '../studio/state/connectionDialogs';
import { useDatagripImportStore } from '../studio/state/datagripImport';

function openEnvironments(): void {
  useEnvironmentsStore().openEditor();
}

function newScript(kind: 'script' | 'smart'): void {
  const layout = useLayoutStore();
  if (!layout.panel.project.visible) layout.toggleProjectPanel();
  useNewScriptRequestStore().request(kind);
}

/** A module or action absent here does nothing. Handlers resolve stores at call time, not import.
 */
const MODULE_ACTIONS: {
  [M in MappedModule]: Record<(typeof MODULE_SHORTCUTS)[M][number], () => void>;
} = {
  studio: {
    'app.new': () => useConnectionDialogStore().openNew(),
    'app.import': () => void useDatagripImportStore().pickAndScanDataGripProject(),
    'app.environments': openEnvironments,
  },
  api: {
    'app.new': () => void openApiRequestTab(),
    'app.newAlternate': () => void openGrpcRequestTab(),
    'app.import': () => void useCollectionsStore().importPostman(),
    'app.environments': openEnvironments,
  },
  automations: {
    'app.new': () => newScript('script'),
    'app.newAlternate': () => newScript('smart'),
    'app.environments': openEnvironments,
  },
  ade: {
    'app.new': () => {
      useAdeAddUiStore().addOpen = true;
    },
    'app.environments': openEnvironments,
  },
  git: {
    'app.new': openActiveRepoTerminal,
    'app.environments': openEnvironments,
  },
};

export function runModuleAction(action: ModuleAction): void {
  const handlers: Partial<Record<AppMode, Partial<Record<ModuleAction, () => void>>>> =
    MODULE_ACTIONS;
  handlers[useModeStore().active]?.[action]?.();
}
