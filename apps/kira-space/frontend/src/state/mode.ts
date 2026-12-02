import type { AppMode } from '@shared/domain/mode';
import { useDebounceFn } from '@vueuse/core';
import { TIMING } from '@workbench/behaviour/timing';
import { fireAndForget } from '@workbench/bridge/fireAndForget';
import { defineStore } from 'pinia';
import { reactive, toRefs } from 'vue';
import { control } from '../bridge/control';

// Which module a window was in, so it reopens into the same one. `windows.bounds_json`'s
// persistence (internal/shell/window.go's Attach) is entirely native-event-driven
// (WindowDidResize/WindowDidMove) with no frontend IPC counterpart, so there is no "on close"
// hook to piggyback on. Mode is pushed on every change instead, through the same debounced-writer
// shape state/layout.ts's patchLayout uses: never a synchronous IPC per mode click, only an
// eventual one after the window has sat on a mode for a beat.
export const useModeStore = defineStore('mode', () => {
  const state = reactive<{ active: AppMode }>({ active: 'git' });

  function writeMode(): void {
    fireAndForget(control.windowsSetMode(state.active), 'mode');
  }

  const scheduleModeWrite = useDebounceFn(writeMode, TIMING.persist);

  // A mode change within TIMING.persist of the window closing must not be lost.
  // control.onFlushBeforeClose/onWindowFlushBeforeClose are the native "about to close/quit"
  // signals Go already blocks the close on (internal/shell/closeflush.go), reliable across both
  // the quit-handshake and per-window-close paths — unlike a browser `beforeunload`, which the
  // Hide()-instead-of-Close() path for the last window never fires.
  function flushModeWrite(): void {
    scheduleModeWrite.cancel();
    writeMode();
  }
  control.onFlushBeforeClose(flushModeWrite);
  control.onWindowFlushBeforeClose(flushModeWrite);

  /** Called once at boot (main.ts's bootstrap), before the app renders. Sets the window's
   *  persisted mode without `setMode`: hydration is not a user action and must not re-schedule a
   *  write of the value it just read. */
  function hydrateMode(mode: AppMode): void {
    state.active = mode;
  }

  function setMode(mode: AppMode): void {
    state.active = mode;
    void scheduleModeWrite();
  }

  return { ...toRefs(state), hydrateMode, setMode };
});
