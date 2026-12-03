import { usePersistedState } from '@workbench/behaviour/persisted';
import { defineStore } from 'pinia';

// Which GitPanel.vue tab shows; one panel across repos. Own store so hostHandlers.ts review.open
// can flip it. Persisted, default Repos; unknown values read as Repos.
type RepoPanelTab = 'repos' | 'review';
const PANEL_TABS: readonly string[] = ['repos', 'review'];

export const useRepoPanelTabStore = defineStore('repoPanelTab', () => {
  const panelTab = usePersistedState<string>('kira.git.panelTab', 'repos');

  function repoPanelTab(): RepoPanelTab {
    return PANEL_TABS.includes(panelTab.value) ? (panelTab.value as RepoPanelTab) : 'repos';
  }

  function setRepoPanelTab(tab: RepoPanelTab): void {
    panelTab.value = tab;
  }

  return { repoPanelTab, setRepoPanelTab };
});
