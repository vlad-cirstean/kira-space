import { defineStore } from 'pinia';
import { reactive } from 'vue';

// Postgres-only, session-only. A console at a bare connection root cannot switch database in the
// script, so "Set as default" remembers the path for openConsoleTab().
export const useConsoleDefaultsStore = defineStore('consoleDefaults', () => {
  const defaults = reactive({} as Record<string, string>);

  function setConsoleDefault(connectionId: string, path: string): void {
    defaults[connectionId] = path;
  }

  function consoleDefaultFor(connectionId: string): string | null {
    return defaults[connectionId] ?? null;
  }

  return { setConsoleDefault, consoleDefaultFor };
});
