import type { PaletteCommand } from '@workbench/shortcuts/palette';
import { useModeStore } from '../state/mode';
import { useTabsStore } from '../state/tabs';
import { studioPaletteCommands } from '../studio/shortcuts/studioCommands';

export const nextTab = (): void => useTabsStore().activateNextTab();
export const prevTab = (): void => useTabsStore().activatePrevTab();
export const closeTab = (): void => useTabsStore().closeActiveTab();

/** Only commands with no other entry point (no button, menu item or chord): the three API
 * ones, registered only in API mode. */
export function appPaletteCommands(isMainWindow: () => boolean): () => PaletteCommand[] {
  const modeStore = useModeStore();
  return () => (isMainWindow() && modeStore.active === 'api' ? studioPaletteCommands() : []);
}
