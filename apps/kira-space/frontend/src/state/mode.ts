import type { AppMode } from '@shared/domain/mode';
import { useDebounceFn } from '@vueuse/core';
import { TIMING } from '@workbench/behaviour/timing';
import { fireAndForget } from '@workbench/bridge/fireAndForget';
import { defineStore } from 'pinia';
import { reactive, toRefs } from 'vue';
import { control } from '../bridge/control';

// Which module a window was in, so it reopens into the same one. `windows.bounds_json` persistence (internal/shell/window.go's Attach) is native-event-driven with no frontend IPC counterpart, so there is no "on close" hook to piggyback on; mode is pushed on every change instead, through the debounced-writer shape of state/layout.ts's patchLayout, never a synchronous IPC per mode click.
export const useModeStore = defineStore('mode', () => {
  const state = reactive<{ active: AppMode }>({ active: 'git' });

  function writeMode(): void {
    fireAndForget(control.windowsSetMode(state.active), 'mode');
  }

  const scheduleModeWrite = useDebounceFn(writeMode, TIMING.persist);

  // A mode change within TIMING.persist of the window closing must not be lost. control.onFlushBeforeClose/onWindowFlushBeforeClose are the native "about to close/quit" signals Go blocks the close on (internal/shell/closeflush.go), reliable across the quit handshake and per-window close, unlike `beforeunload`, which the Hide()-instead-of-Close() path for the last window never fires.
  function flushModeWrite(): void {
    scheduleModeWrite.cancel();
    writeMode();
  }
  control.onFlushBeforeClose(flushModeWrite);
  control.onWindowFlushBeforeClose(flushModeWrite);

  /** Called once at boot (main.ts's bootstrap) before the app renders. Sets the persisted mode without `setMode`: hydration is not a user action and must not re-schedule a write of the value just read. */
  function hydrateMode(mode: AppMode): void {
    state.active = mode;
  }

  function setMode(mode: AppMode): void {
    state.active = mode;
    void scheduleModeWrite();
  }

  return { ...toRefs(state), hydrateMode, setMode };
});
