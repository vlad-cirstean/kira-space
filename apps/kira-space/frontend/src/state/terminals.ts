import { createTerminalsStore } from '@workbench/state/createTerminalsStore';
import { control } from '../bridge/control';
import { useSettingsStore } from './settings';
import { createTerminalFileLinks } from './terminalFileLinks';

// Terminal registry: session state by tab id, plus output routing. In `state/` because biome.json
// bars `repo/**` from `views/**`. Store skeleton:
// packages/workbench/src/state/createTerminalsStore.ts.

// The fallback cwd is read lazily, so this module needs no store at init.
export const terminalFileLinks = createTerminalFileLinks(
  (id) => useTerminalsStore().terminalSession(id)?.cwd ?? '',
);

export const useTerminalsStore = createTerminalsStore(control, {
  appearance: () => useSettingsStore().appearance,
  openExternal: control.openExternal,
  fileLinks: terminalFileLinks,
});
