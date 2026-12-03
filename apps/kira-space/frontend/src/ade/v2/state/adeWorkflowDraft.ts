import { guardedDraftState } from '@workbench/behaviour/guardedDraft';
import { defineStore } from 'pinia';
import { computed, ref } from 'vue';
import { detachedStep, type Overridable, referenceStep, resetKey } from '../board/stepLibrary';
import { cloneWorkflow, runnableSteps, stepIdFor } from '../board/workflowForm';
import {
  addResult,
  addStep,
  clearRoute,
  clearStaleImplementers,
  insertStep,
  moveStep,
  patchResult,
  removeResult,
  removeStep,
  renameStepRefs,
  setRoute,
  setStart,
} from '../board/workflowGraph';
import type { StepKind, StepResult, Workflow, WorkflowStep } from '../wire';

export interface Selection {
  stepId: string;
}

// Graph editor draft: copy of the last valid workflow. Save writes it with the hash it was built
// on; pushes never replace unsaved edits.
export const useAdeWorkflowDraftStore = defineStore('adeWorkflowDraft', () => {
  const { draft, baseHash, dirty } = guardedDraftState<Workflow | null>(null);
  const selection = ref<Selection | null>(null);
  /** Bumped on selecting another step, not when an id follows its name. */
  const selectionKey = ref(0);
  /** Ids of steps added since open or last save; their id follows the name. */
  const fresh = ref(new Set<string>());

  const step = computed(
    () => draft.value?.steps.find((s) => s.id === selection.value?.stepId) ?? null,
  );
  const canSkip = computed(() => runnableSteps(draft.value?.steps ?? []) > 1);

  function open(wf: Workflow | null, hash = ''): void {
    draft.value = wf ? cloneWorkflow(wf) : null;
    baseHash.value = hash;
    dirty.value = false;
    selection.value = null;
    selectionKey.value++;
    fresh.value = new Set();
  }
  function edit(next: Workflow): void {
    const wf = clearStaleImplementers(next);
    draft.value = wf;
    dirty.value = true;
    const sel = selection.value;
    if (sel && !wf.steps.some((s) => s.id === sel.stepId)) selection.value = null;
  }
  /** After a save: ids of added steps stop following their name. */
  function markSaved(): void {
    fresh.value = new Set();
  }
  function select(sel: Selection | null): void {
    selection.value = sel;
    selectionKey.value++;
  }

  const wf = (): Workflow | null => draft.value;
  function patchWorkflow(p: Partial<Pick<Workflow, 'name'>>): void {
    if (draft.value) edit({ ...draft.value, ...p });
  }
  /** A step's id follows its name until the first save. */
  function patchStep(stepId: string, p: Partial<WorkflowStep>): void {
    const w = wf();
    if (!w) return;
    let next: Workflow = {
      ...w,
      steps: w.steps.map((x) => (x.id === stepId ? { ...x, ...p } : x)),
    };
    if (p.name !== undefined && fresh.value.has(stepId)) {
      const id = stepIdFor(
        p.name,
        w.steps.filter((x) => x.id !== stepId).map((x) => x.id),
      );
      if (id !== stepId) {
        next = renameStepRefs(next, stepId, id);
        fresh.value.delete(stepId);
        fresh.value.add(id);
        if (selection.value?.stepId === stepId) selection.value = { stepId: id };
      }
    }
    edit(next);
  }
  function replaceStep(next: WorkflowStep): void {
    const w = wf();
    if (w) edit({ ...w, steps: w.steps.map((x) => (x.id === next.id ? next : x)) });
  }
  /** New step of `kind` at the end or after `afterId`; becomes the selection. */
  function createStep(kind: StepKind, afterId?: string): void {
    const w = wf();
    if (!w) return;
    const r = addStep(w, kind, afterId);
    edit(r.wf);
    fresh.value.add(r.stepId);
    select({ stepId: r.stepId });
  }
  /** Library step `lib` at the end or after `afterId`; becomes the selection. */
  function createFromLibrary(lib: WorkflowStep, afterId?: string): void {
    const w = wf();
    if (!w) return;
    const r = insertStep(
      w,
      (taken) => referenceStep(lib, taken, stepIdFor(lib.id, taken)),
      afterId,
    );
    edit(r.wf);
    select({ stepId: r.stepId });
  }
  function detach(stepId: string): void {
    const w = wf();
    const s = w?.steps.find((x) => x.id === stepId);
    if (s) replaceStep(detachedStep(s));
  }
  /** One overridden field of a reference back at the library step's value. */
  function resetField(stepId: string, lib: WorkflowStep, key: Overridable): void {
    const s = wf()?.steps.find((x) => x.id === stepId);
    if (s) replaceStep(resetKey(s, lib, key));
  }
  function deleteStep(stepId: string): void {
    const w = wf();
    if (w) edit(removeStep(w, stepId));
  }
  function moveStepBy(stepId: string, delta: -1 | 1): void {
    const w = wf();
    if (w) edit(moveStep(w, stepId, delta));
  }
  function makeStart(stepId: string): void {
    const w = wf();
    if (w) edit(setStart(w, stepId));
  }
  function route(stepId: string, resultId: string, target: string): void {
    const w = wf();
    if (w) edit(setRoute(w, stepId, resultId, target));
  }
  function clear(stepId: string, resultIds: string[]): void {
    const w = wf();
    if (w) edit(clearRoute(w, stepId, resultIds));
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
    selection,
    selectionKey,
    step,
    canSkip,
    open,
    markSaved,
    select,
    patchWorkflow,
    patchStep,
    replaceStep,
    createStep,
    createFromLibrary,
    detach,
    resetField,
    moveStepBy,
    deleteStep,
    makeStart,
    route,
    clear,
    createResult,
    deleteResult,
    changeResult,
  };
});
