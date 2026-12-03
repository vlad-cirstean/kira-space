import { reactive } from 'vue';

/**
 * One entry per open repo workspace, get-or-create. The Map itself is `reactive()`, so a computed
 * reading `stateFor(id)` before creation reruns once created.
 */
export function createPerRepoState<T extends object>(
  init: () => T,
): {
  stateFor(repoId: string): T;
  drop(repoId: string): void;
  readonly all: ReadonlyMap<string, T>;
} {
  // Vue's UnwrapNestedRefs does not resolve through a generic T: cast once here, not per call site.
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
