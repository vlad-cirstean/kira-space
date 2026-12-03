import { defineStore } from 'pinia';
import { reactive } from 'vue';

// Postgres-only, renderer-only, session-only: never persisted or sent to the engine.
// A console opened at a bare connection root (path === '') cannot change its target database from the script, so "Set as default" on a database/schema row remembers the row's encoded path here and openConsoleTab() substitutes it.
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
