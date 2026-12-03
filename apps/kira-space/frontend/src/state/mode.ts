import type { AppMode } from '@shared/domain/mode';
import { useDebounceFn } from '@vueuse/core';
import { TIMING } from '@workbench/behaviour/timing';
import { fireAndForget } from '@workbench/bridge/fireAndForget';
import { defineStore } from 'pinia';
import { reactive, toRefs } from 'vue';
import { control } from '../bridge/control';

// Module a window was in, so it reopens there; pushed on change via a debounced writer, as native
// close has no frontend hook.
export const useModeStore = defineStore('mode', () => {
  const state = reactive<{ active: AppMode }>({ active: 'git' });

  function writeMode(): void {
    fireAndForget(control.windowsSetMode(state.active), 'mode');
  }

  const scheduleModeWrite = useDebounceFn(writeMode, TIMING.persist);

  // A mode change within TIMING.persist of closing must not be lost: Go blocks close on
  // onFlushBeforeClose; `beforeunload` never fires on the last window's Hide().
  function flushModeWrite(): void {
    scheduleModeWrite.cancel();
    writeMode();
  }
  control.onFlushBeforeClose(flushModeWrite);
  control.onWindowFlushBeforeClose(flushModeWrite);

  /**
   * Called once at boot before render. Sets the persisted mode without `setMode`: hydration must
   * not re-schedule a write of the value just read.
   */
  function hydrateMode(mode: AppMode): void {
    state.active = mode;
  }

  function setMode(mode: AppMode): void {
    state.active = mode;
    void scheduleModeWrite();
  }

  return { ...toRefs(state), hydrateMode, setMode };
});
