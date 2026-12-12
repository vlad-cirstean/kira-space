import { guardedDraftState } from '@workbench/behaviour/guardedDraft';
import { defineStore } from 'pinia';
import { computed, ref } from 'vue';
import { cloneWorkflow } from '../board/workflowForm';
import { addResult, patchResult, removeResult, setRoute } from '../board/workflowGraph';
import type { StepResult, Workflow, WorkflowStep } from '../wire';

export interface Selection {
  stepId: string;
}

// Step editor draft: copy of the last valid library step. Save writes it with the hash it was
// built on; pushes never replace unsaved edits.
export const useAdeWorkflowDraftStore = defineStore('adeWorkflowDraft', () => {
  const { draft, baseHash, dirty } = guardedDraftState<Workflow | null>(null);
  const selection = ref<Selection | null>(null);

  const step = computed(
    () => draft.value?.steps.find((s) => s.id === selection.value?.stepId) ?? null,
  );

  function open(wf: Workflow | null, hash = ''): void {
    draft.value = wf ? cloneWorkflow(wf) : null;
    baseHash.value = hash;
    dirty.value = false;
    selection.value = null;
  }
  function edit(next: Workflow): void {
    draft.value = next;
    dirty.value = true;
  }
  function select(sel: Selection | null): void {
    selection.value = sel;
  }

  const wf = (): Workflow | null => draft.value;
  function patchStep(stepId: string, p: Partial<WorkflowStep>): void {
    const w = wf();
    if (w) edit({ ...w, steps: w.steps.map((x) => (x.id === stepId ? { ...x, ...p } : x)) });
  }
  function replaceStep(next: WorkflowStep): void {
    const w = wf();
    if (w) edit({ ...w, steps: w.steps.map((x) => (x.id === next.id ? next : x)) });
  }
  function route(stepId: string, resultId: string, target: string): void {
    const w = wf();
    if (w) edit(setRoute(w, stepId, resultId, target));
  }
  function createResult(stepId: string): void {
    const w = wf();
    if (w) edit(addResult(w, stepId));
  }
  function deleteResult(stepId: string, resultId: string): void {
    const w = wf();
    if (w) edit(removeResult(w, stepId, resultId));
  }
  function changeResult(
    stepId: string,
    resultId: string,
    p: Partial<Pick<StepResult, 'id' | 'ok' | 'description'>>,
  ): void {
    const w = wf();
    if (w) edit(patchResult(w, stepId, resultId, p));
  }

  return {
    draft,
    dirty,
    baseHash,
    step,
    open,
    select,
    patchStep,
    replaceStep,
    route,
    createResult,
    deleteResult,
    changeResult,
  };
});
