/**
 * Status bar blame readout. Owner token: the incoming tab mounts before the outgoing one tears
 * down, so a late release could blank it.
 */
import { defineStore } from 'pinia';
import { reactive, toRefs } from 'vue';
import type { BlameLineState } from '../views/repo/blameLine';

export const useBlameStatusStore = defineStore('blameStatus', () => {
  const state = reactive({
    status: { kind: 'none' } as BlameLineState,
    /**
     * Set by the current owner; `StatusBar.vue` calls it with the shown sha. Not `markRaw`: Vue's
     * `reactive` proxies plain objects, not functions.
     */
    reveal: null as ((sha: string) => void) | null,
  });

  let owner: symbol | undefined;

  /**
   * Claims the readout (on mount and on editor focus); returns the token every publish/release must
   * present. `reveal` null: item shows disabled.
   */
  function claimBlameStatus(reveal: ((sha: string) => void) | null): symbol {
    const token = Symbol('blameStatusOwner');
    owner = token;
    state.reveal = reveal;
    return token;
  }

  function publishBlameStatus(token: symbol, status: BlameLineState): void {
    if (token !== owner) return;
    state.status = status;
  }

  /**
   * No-op unless `token` still owns the readout: the outgoing tab's late teardown must not blank a
   * later claim.
   */
  function releaseBlameStatus(token: symbol): void {
    if (token !== owner) return;
    owner = undefined;
    state.status = { kind: 'none' };
    state.reveal = null;
  }

  return { ...toRefs(state), claimBlameStatus, publishBlameStatus, releaseBlameStatus };
});
