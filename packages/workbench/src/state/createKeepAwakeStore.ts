import { defineStore } from 'pinia';
import { reactive, toRefs } from 'vue';
import type { KeepAwakeStatus } from '../bridge/wireTypes';
import { hydrateThenSubscribe } from './hydrateThenSubscribe';

// The shared half (hydrate, subscribe, the manual toggle). `extend` lets an app add actions of its
// own, createLayoutStore.ts's own pattern applied here: this window's own toggle must never
// lag its own click, and a later broadcast arrival (this window's own echo, or another window's)
// reapplies the identical value, a harmless no-op.

export interface KeepAwakeControl {
  keepAwakeStatus(): Promise<KeepAwakeStatus>;
  keepAwakeSetManual(enabled: boolean): Promise<KeepAwakeStatus>;
  onKeepAwakeChanged(cb: (status: KeepAwakeStatus) => void): () => void;
}

export interface KeepAwakeStoreActions {
  state: { status: KeepAwakeStatus };
  setKeepAwakeManual(on: boolean): Promise<void>;
}

const DEFAULT_STATUS: KeepAwakeStatus = { manual: false, supported: false, error: '' };

// `extend` is required, even for a caller with nothing to add (`() => ({})`) — see
// createLayoutStore.ts's own doc comment for why a call that leaves `E` uninferred breaks Pinia's
// action/state extraction for the whole store.
export function createKeepAwakeStore<E extends Record<string, unknown> = Record<string, never>>(
  control: KeepAwakeControl,
  extend: (actions: KeepAwakeStoreActions) => E,
) {
  return defineStore('keepAwake', () => {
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

    const extra = extend({ state, setKeepAwakeManual });

    return { ...toRefs(state), initKeepAwake, setKeepAwakeManual, ...extra };
  });
}
