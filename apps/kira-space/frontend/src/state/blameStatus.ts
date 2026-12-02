/**
 * The status bar's blame readout. Cross-view state: written by `useInlineBlame.ts` (repo file
 * view, diff editors, task Files viewer), read by `workbench/StatusBar.vue`, neither importing the
 * other (the same direction `state/tabs.ts:68`-`70` already documents for cross-view state).
 *
 * Owner token: `MainView.vue`'s active-view switch mounts an incoming file tab's view around the
 * outgoing one's teardown, so without a token the departing tab's `releaseBlameStatus`
 * could blank a readout the arriving tab had already published. One owner at a time, last claim
 * wins.
 */
import { defineStore } from 'pinia';
import { reactive, toRefs } from 'vue';
import type { BlameLineState } from '../views/repo/blameLine';

export const useBlameStatusStore = defineStore('blameStatus', () => {
  const state = reactive({
    status: { kind: 'none' } as BlameLineState,
    /** Set by whoever currently owns the readout; `StatusBar.vue` calls it with the shown sha. Held
     *  as-is (no `markRaw`) — Vue's `reactive` proxies plain objects and arrays, not functions. */
    reveal: null as ((sha: string) => void) | null,
  });

  let owner: symbol | undefined;

  /** Called by a mount that wants to own the readout, and again when its editor takes focus.
   *  Returns the token every later publish/release call must present. `reveal` null: no reveal
   *  action (the status item shows disabled). */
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

  /** No-ops unless `token` still owns the readout — a later claim (the incoming tab) must not be
   *  blanked by the outgoing tab's own teardown running after it. */
  function releaseBlameStatus(token: symbol): void {
    if (token !== owner) return;
    owner = undefined;
    state.status = { kind: 'none' };
    state.reveal = null;
  }

  return { ...toRefs(state), claimBlameStatus, publishBlameStatus, releaseBlameStatus };
});
