import { usePersistedState } from '@workbench/behaviour/persisted';
import { defineStore } from 'pinia';
import { reactive } from 'vue';

// How the Activity list renders. Preferences are per device; which long entries are expanded stays
// in memory only.
export const useAdeDetailsListStore = defineStore('adeDetailsList', () => {
  const showTimeline = usePersistedState('kira.ade.details.timeline', false);

  // Branch additions are noise next to notes and proof; Show all brings them back.
  const showAllEvents = usePersistedState('kira.ade.details.showAll', false);

  const showDbAudit = usePersistedState('kira.ade.details.dbAudit', true);

  function setShowDbAudit(on: boolean): void {
    showDbAudit.value = on;
  }

  function setShowTimeline(on: boolean): void {
    showTimeline.value = on;
  }

  function setShowAllEvents(on: boolean): void {
    showAllEvents.value = on;
  }

  // Survives the Activity tab remounting, so kept scroll lands on the same layout.
  const expanded = reactive(new Set<string>());

  function isExpanded(key: string): boolean {
    return expanded.has(key);
  }

  function setExpanded(key: string, on: boolean): void {
    if (on) expanded.add(key);
    else expanded.delete(key);
  }

  return {
    showTimeline,
    setShowTimeline,
    showAllEvents,
    setShowAllEvents,
    showDbAudit,
    setShowDbAudit,
    expanded,
    isExpanded,
    setExpanded,
  };
});
