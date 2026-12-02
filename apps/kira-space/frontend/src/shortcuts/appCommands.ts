import type { PaletteCommand } from '@workbench/shortcuts/palette';
import { useModeStore } from '../state/mode';
import { useTabsStore } from '../state/tabs';
import { studioPaletteCommands } from '../studio/shortcuts/studioCommands';

/** Tab stepping and closing for the Window menu. */
export const nextTab = (): void => useTabsStore().activateNextTab();
export const prevTab = (): void => useTabsStore().activatePrevTab();
export const closeTab = (): void => useTabsStore().closeActiveTab();

/** The palette holds only commands with no other entry point (no button, menu item or chord);
 *  today the three API ones, which only API mode registers. Call once from App setup. */
export function appPaletteCommands(isMainWindow: () => boolean): () => PaletteCommand[] {
  const modeStore = useModeStore();
  return () => (isMainWindow() && modeStore.active === 'api' ? studioPaletteCommands() : []);
}
