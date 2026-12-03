import type { App } from 'vue';
import { useRepoLinksStore } from '../../../repo/state/repoLinks';
import { useAdeBoardUiStore } from './adeBoardUi';
import { useAdeDetailsListStore } from './adeDetailsList';
import { useAdeDialogsStore } from './adeDialogs';
import { useAdeOpsStore } from './adeOps';
import { useAdeRepoGateStore } from './adeRepoGate';
import { useAdeStageDialogStore } from './adeStageDialog';
import { useAdeTakeOverStore } from './adeTakeOver';
import { useAdeTerminalsStore } from './adeTerminals';

let activated = false;

// A watcher made under a component instance pins its tree after unmount; stores owning watchers,
// queries or mutations are created here, instance-free.
export function activateAdeStores(app: App): void {
  if (activated) return;
  activated = true;
  app.runWithContext(() => {
    useRepoLinksStore();
    useAdeBoardUiStore();
    useAdeDetailsListStore();
    useAdeOpsStore();
    useAdeDialogsStore();
    useAdeStageDialogStore();
    useAdeTakeOverStore();
    useAdeRepoGateStore();
    useAdeTerminalsStore();
  });
}
