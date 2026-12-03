import { createTerminalsStore } from '@workbench/state/createTerminalsStore';
import { control } from '../bridge/control';
import { useSettingsStore } from './settings';
import { createTerminalFileLinks } from './terminalFileLinks';

// The terminal registry — session state by tab id, plus output routing. Lives in
// `state/`, not `repo/state/`: biome.json forbids `repo/**` importing `views/**` and `views/**`
// importing `workbench/**`, so `state/` is the one layer GitPanel.vue (the indicator),
// TabStrip.vue (the "+"), state/tabKinds.ts (dropResources) and views/repo/ (the renderer) can
// all reach.
//
// The store skeleton lives in packages/workbench/src/state/createTerminalsStore.ts (also
// instantiated for Docker exec). This file is the app's `control` wiring.

// The fallback cwd is read lazily, so this module needs no store at init.
export const terminalFileLinks = createTerminalFileLinks(
  (id) => useTerminalsStore().terminalSession(id)?.cwd ?? '',
);

export const useTerminalsStore = createTerminalsStore(control, {
  appearance: () => useSettingsStore().appearance,
  openExternal: control.openExternal,
  fileLinks: terminalFileLinks,
});
