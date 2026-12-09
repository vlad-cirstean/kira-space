import { t } from '@theme/i18n';
import type { PaletteCommand } from '@workbench/shortcuts/palette';
import { coreControl } from '../bridge/coreControl';
import { useModeStore } from '../state/mode';
import { useTabsStore } from '../state/tabs';
import { studioPaletteCommands } from '../studio/shortcuts/studioCommands';

export const nextTab = (): void => useTabsStore().activateNextTab();
export const prevTab = (): void => useTabsStore().activatePrevTab();
export const closeTab = (): void => useTabsStore().closeActiveTab();

/** Stop all in any window (also in the App menu, by owner request), then the commands with no
 * other entry point (button, menu item, chord): the API ones, API mode only. */
export function appPaletteCommands(isMainWindow: () => boolean): () => PaletteCommand[] {
  const modeStore = useModeStore();
  // Built per call: a label made once would keep the locale of first load.
  const stopAll = (): PaletteCommand => ({
    id: 'work.stopAll',
    label: t('common.action.stopAll.label'),
    run: () => void coreControl.workAskStopAll(''),
  });
  return () => [
    stopAll(),
    ...(isMainWindow() && modeStore.active === 'api' ? studioPaletteCommands() : []),
  ];
}
