import type { ScriptKind } from '@shared/domain/scripts';
import { defineStore } from 'pinia';
import { ref } from 'vue';

// A New / New Alternate shortcut asks for a script; the panel's create flow answers. A request
// waits for the v-if'd panel.
export const useNewScriptRequestStore = defineStore('newScriptRequest', () => {
  const requested = ref<ScriptKind | null>(null);

  function request(kind: ScriptKind): void {
    requested.value = kind;
  }

  function take(): ScriptKind | null {
    const kind = requested.value;
    requested.value = null;
    return kind;
  }

  return { requested, request, take };
});
