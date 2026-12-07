import type { GitCredentialPrompt } from '@shared/domain/git';
import { rehydrator } from '@workbench/state/hydrateThenSubscribe';
import { defineStore } from 'pinia';
import { ref } from 'vue';
import { control } from '../bridge/control';

// The Go relay's snapshot of open git credential prompts. Never logged or persisted: the typed
// secret lives only in the dialog and `answer`.
export const useGitCredentialStore = defineStore('gitCredential', () => {
  const prompts = ref<GitCredentialPrompt[]>([]);

  const hydrateRelayPrompts = rehydrator({
    snapshot: () => control.gitCredentialPending(),
    subscribe: (cb) => control.onGitCredentialChanged(cb),
    apply: (list) => {
      prompts.value = [...list];
    },
  });

  /** `null` is a dismissal. */
  async function answer(requestId: string, secret: string | null): Promise<void> {
    try {
      await control.gitCredentialProvide(requestId, secret);
    } catch {
      // the relay's own bound already ended the wait — nothing to log or recover.
    }
  }

  return { prompts, hydrateRelayPrompts, answer };
});
