import { reactive } from 'vue';

/** One entry per open repo workspace, get-or-create, the reactive-`Map` pattern `worktrees.ts` and the task Files tab's search state each implemented: the Map itself is wrapped in `reactive()`, not just each value, so a computed or template reading `stateFor(id)` before an entry exists reruns once one is created (a plain Map makes that first `.get()` untracked).
 * Not a Pinia store itself: each store composes this helper for its own per-repo state and keeps its own `drop*`/`collapse*` wrapper where dropping needs more than the Map deletion (`search.ts`'s `repoBySearchId` cleanup, `worktrees.ts`'s `release`). */
export function createPerRepoState<T extends object>(
  init: () => T,
): {
  stateFor(repoId: string): T;
  drop(repoId: string): void;
  readonly all: ReadonlyMap<string, T>;
} {
  // Vue's UnwrapNestedRefs does not resolve through a generic T: cast once here, not at every call site.
  const byRepo = reactive(new Map<string, T>()) as Map<string, T>;

  return {
    stateFor(repoId: string): T {
      let state = byRepo.get(repoId);
      if (!state) {
        state = reactive(init()) as T;
        byRepo.set(repoId, state);
      }
      return state;
    },
    drop(repoId: string): void {
      byRepo.delete(repoId);
    },
    get all(): ReadonlyMap<string, T> {
      return byRepo;
    },
  };
}
