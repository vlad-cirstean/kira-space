import type { ApiUnlockResult, ApiVariableEdit } from '@shared/domain/apiConfig';
import { useTaskAction } from '@workbench/behaviour/asyncAction';
import { queryClient } from '@workbench/state/queryClient';
import { defineStore } from 'pinia';
import { ref } from 'vue';
import { editVariables, unlockVariables } from './apiQueries';

export function cellKey(ownerId: string, name: string): string {
  return `${ownerId}\u0000${name}`;
}

// Variables tab UI state; rows are query data, every edit goes through `edit`.
export const useVariablesMatrixStore = defineStore('variablesMatrix', () => {
  const filter = ref('');
  /** Collection behind the default column; '' means the first. */
  const collectionId = ref('');
  /** Narrow mode's one column; null follows the active environment. */
  const shownOwnerId = ref<string | null>(null);
  const editing = ref<string | null>(null);
  const rowEdit = ref<{ name: string; mode: 'rename' | 'describe' } | null>(null);
  const addingEnvironment = ref(false);
  /** Last rename: requests are not rewritten, so the tab offers a search for the old name. */
  const renamed = ref<{ from: string; to: string } | null>(null);
  const newRowFocus = ref(0);
  const surface = useTaskAction({ queryClient });

  async function edit(edits: ApiVariableEdit[]): Promise<boolean> {
    // The task thunk hands the edits over once so this never-unmounting store does not keep the
    // typed secret.
    let held: ApiVariableEdit[] | null = edits;
    return surface.run(() => {
      const mine = held ?? [];
      held = null;
      return editVariables(mine);
    });
  }

  /**
   * Always asks `confirm` first: unlocking writes plain text. A yes goes through the reveal gate.
   * False when nothing unlocked.
   */
  async function unlock(
    edits: ApiVariableEdit[],
    confirm: () => Promise<boolean>,
  ): Promise<boolean> {
    if (!(await confirm())) return false;
    let outcome = 'done' as ApiUnlockResult['outcome'];
    const ran = await surface.run(async () => {
      outcome = await unlockVariables(edits, true);
    });
    return ran && outcome === 'done';
  }

  function startEditing(key: string): void {
    editing.value = key;
  }

  function stopEditing(): void {
    editing.value = null;
  }

  /** Opens the tab on a collection's default column. */
  function focusCollection(id: string): void {
    collectionId.value = id;
  }

  return {
    filter,
    collectionId,
    shownOwnerId,
    editing,
    rowEdit,
    addingEnvironment,
    renamed,
    newRowFocus,
    error: surface.error,
    dismissError: surface.reset,
    fail: surface.fail,
    edit,
    unlock,
    startEditing,
    stopEditing,
    focusCollection,
  };
});
