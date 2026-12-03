import type { KeepAwakeStatus } from '@workbench/bridge/wireTypes';
import { hydrateThenSubscribe } from '@workbench/state/hydrateThenSubscribe';
import { defineStore } from 'pinia';
import { reactive, toRefs } from 'vue';
import { control } from '../bridge/control';

const DEFAULT_STATUS: KeepAwakeStatus = { manual: false, supported: false, error: '' };

// The agent-aware leaf saves through the Settings dialog; this store holds the manual toggle.
// This window's toggle must never lag its click; a later broadcast (own echo or another window's) reapplies the identical value, a harmless no-op.
export const useKeepAwakeStore = defineStore('keepAwake', () => {
  const state = reactive({ status: DEFAULT_STATUS as KeepAwakeStatus });

  let unsubscribeKeepAwake: (() => void) | null = null;

  // initKeepAwake both hydrates and subscribes — a window opened after another window toggled
  // keep-awake must not render stale (SetManual is process-wide, not window-scoped).
  async function initKeepAwake(): Promise<void> {
    unsubscribeKeepAwake?.();
    unsubscribeKeepAwake = null;
    unsubscribeKeepAwake = await hydrateThenSubscribe({
      snapshot: () => control.keepAwakeStatus(),
      subscribe: (cb) => control.onKeepAwakeChanged(cb),
      apply: (status) => {
        state.status = status;
      },
    });
  }

  async function setKeepAwakeManual(on: boolean): Promise<void> {
    state.status = await control.keepAwakeSetManual(on);
  }

  return { ...toRefs(state), initKeepAwake, setKeepAwakeManual };
});
