import { defineStore } from 'pinia';
import { usePersistedState } from '../behaviour/persisted';

const KEPT = 10;

// Picks per picker kind (`ade.branch`, `ade.task`, `palette`), newest first; per device.
export const usePickerRecentsStore = defineStore('pickerRecents', () => {
  const byKey = usePersistedState('kira.picker.recents', {} as Record<string, string[]>);

  function recent(key: string): readonly string[] {
    return byKey.value[key] ?? [];
  }
  function note(key: string, value: string): void {
    byKey.value = {
      ...byKey.value,
      [key]: [value, ...recent(key).filter((v) => v !== value)].slice(0, KEPT),
    };
  }
  return { recent, note };
});
