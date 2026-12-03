import { useMutationAction } from '@workbench/behaviour/asyncAction';
import { defineStore } from 'pinia';
import { computed, ref } from 'vue';
import { stageSessions } from '../board/stageSessions';
import { stepMoves } from '../board/stepMoves';
import { usePlanModel } from '../plan/usePlanModel';
import { useDismissHandover, useNextPass, useSetTaskStep, useStepDone } from '../queries';
import { useSessions } from '../readQueries';
import type { Handover } from '../wire';
import { useAdeBoardUiStore } from './adeBoardUi';
import { useAdeDialogsStore } from './adeDialogs';
import { useAdeOpsStore } from './adeOps';
import { timedCall } from './refusalTiming';

interface KeptMove {
  mode: 'move' | 'pass';
  asked: string;
  picked: string | null;
  typed: string | null;
  closeChoice: 'close' | 'keep';
  seeded: Handover | null;
}

// Every opener (step mover, task menu, Next stage, routed `handover` prompt) goes through here.
// Pass mode fixes the target to the orchestrator's first step.
export const useAdeStageDialogStore = defineStore('adeStageDialog', () => {
  const { model } = usePlanModel();
  const stepDone = useStepDone();
  const setStep = useSetTaskStep();
  const nextPass = useNextPass();
  const dismissM = useDismissHandover();
  const sessions = useSessions();
  const ops = useAdeOpsStore();
  const ui = useAdeBoardUiStore();
  const dialogs = useAdeDialogsStore();

  const taskId = ref<string | null>(null);
  /** Opened by the routed `handover` prompt rather than by a board action. */
  const routed = ref(false);
  const mode = ref<'move' | 'pass'>('move');
  /** '' = the natural next one. */
  const asked = ref('');
  /** Null until picked, so defaults follow the board as it loads. */
  const picked = ref<string | null>(null);
  const typed = ref<string | null>(null);
  /** Whether the move closes the sessions of the stage left. */
  const closeChoice = ref<'close' | 'keep'>('close');
  /** The board snapshot may not list it yet. */
  const seeded = ref<Handover | null>(null);

  const card = computed(() => (taskId.value ? (model.value?.cardFor(taskId.value) ?? null) : null));
  const fromStepId = computed(() => {
    const c = card.value;
    if (!c) return '';
    return c.progress.finished ? 'done' : (c.progress.step?.id ?? c.task.entryStepId);
  });
  const moves = computed(() =>
    card.value ? stepMoves(card.value.blocks, fromStepId.value, card.value.task.runs) : null,
  );
  const draft = computed(() => {
    if (mode.value === 'pass') return null;
    const board = card.value?.task.handoverDrafts.find((d) => d.fromStepId === fromStepId.value);
    if (board) return board;
    const seed = seeded.value;
    return seed && seed.taskId === taskId.value && seed.fromStepId === fromStepId.value
      ? seed
      : null;
  });
  /** The first step a pass enters. */
  const passStep = computed(
    () => moves.value?.options.find((o) => o.id !== 'done' && !o.skipped) ?? null,
  );
  const prefill = computed(() => draft.value?.body ?? '');
  const toStepId = computed({
    get: () =>
      mode.value === 'pass'
        ? (passStep.value?.id ?? '')
        : (picked.value ?? (asked.value || (moves.value?.next?.id ?? ''))),
    set: (v: string) => {
      picked.value = v;
    },
  });
  const notes = computed({
    get: () => typed.value ?? prefill.value,
    set: (v: string) => {
      typed.value = v;
    },
  });
  /** Sessions the move leaves behind; follows the picked target. */
  const closable = computed(() =>
    stageSessions(
      sessions.data.value?.sessions ?? [],
      taskId.value ?? '',
      fromStepId.value,
      toStepId.value,
    ),
  );
  /** Restored on the task's next open. */
  const kept = new Map<string, KeptMove>();
  /** The ADE shell's mount is alive: only it shows a non-routed dialog. */
  const boardMounted = ref(false);
  const isOpen = computed(() => taskId.value !== null && card.value !== null);

  function restore(k: KeptMove): void {
    mode.value = k.mode;
    asked.value = k.asked;
    picked.value = k.picked;
    typed.value = k.typed;
    closeChoice.value = k.closeChoice;
    seeded.value = k.seeded;
  }

  function open(
    args: {
      taskId: string;
      toStepId?: string;
      routed?: boolean;
      seed?: Handover | null;
    },
    startMode: 'move' | 'pass' = 'move',
  ): void {
    taskId.value = args.taskId;
    mode.value = startMode;
    routed.value = args.routed ?? false;
    asked.value = args.toStepId ?? '';
    picked.value = null;
    typed.value = null;
    closeChoice.value = 'close';
    seeded.value = args.seed ?? null;
    const k = kept.get(args.taskId);
    kept.delete(args.taskId);
    if (k && k.mode === startMode) {
      restore(k);
      seeded.value = args.seed ?? k.seeded;
    }
  }

  function openPass(id: string): void {
    open({ taskId: id }, 'pass');
  }

  function close(): void {
    taskId.value = null;
    seeded.value = null;
  }

  /** Closes at once and runs the move detached; a refusal reopens the dialog with the typed
   * notes, else keeps them for the next open. */
  function submit(): boolean {
    const c = card.value;
    const m = moves.value;
    if (!c || !m || !toStepId.value) return false;
    const id = c.task.id;
    const sendNotes = notes.value !== prefill.value ? { notes: notes.value } : {};
    const closing =
      closable.value.length > 0 && closeChoice.value === 'close' ? { closeSessions: true } : {};
    const from = fromStepId.value;
    const to = toStepId.value;
    const manual = c.progress.step?.kind === 'manual' && !c.progress.finished;
    const isPass = mode.value === 'pass';
    const passNotes = notes.value.trim() === '' ? {} : { notes: notes.value };
    const advance = manual && to === m.next?.id;
    const snapshot: KeptMove = {
      mode: mode.value,
      asked: asked.value,
      picked: picked.value,
      typed: typed.value,
      closeChoice: closeChoice.value,
      seeded: seeded.value,
    };
    close();
    const kind = isPass ? 'nextPass' : 'setStep';
    const opId = `${kind}:${id}`;
    const timed = timedCall(async () => {
      if (isPass) {
        await nextPass.mutateAsync({ taskId: id, fromStepId: from, ...passNotes, ...closing });
      } else if (advance) {
        await stepDone.mutateAsync({ taskId: id, ...sendNotes, ...closing });
      } else {
        await setStep.mutateAsync({
          taskId: id,
          stepId: to,
          fromStepId: from,
          ...sendNotes,
          ...closing,
        });
      }
    });
    void ops.run({ id: opId, kind, taskId: id }, timed.call).then((ok) => {
      if (ok) return;
      // A live op of the same id means a duplicate submit, not a failure.
      if (ops.isRunning(opId)) return;
      ui.select(id);
      kept.set(id, snapshot);
      const free = taskId.value === null && ui.runTaskId === null && dialogs.spec === null;
      if (!timed.prompt() || !free || !boardMounted.value) return;
      open({ taskId: id });
    });
    return true;
  }

  const dismissal = useMutationAction(dismissM);
  async function dismiss(): Promise<boolean> {
    return taskId.value ? dismissal.run({ taskId: taskId.value }) : true;
  }

  const error = computed(() => dismissal.error.value ?? '');
  /** Edits the draft would lose on close. */
  const dirty = computed(() => notes.value !== prefill.value);

  return {
    taskId,
    mode,
    passStep,
    toStepId,
    notes,
    error,
    dirty,
    card,
    moves,
    fromStepId,
    draft,
    closable,
    closeChoice,
    routed,
    isOpen,
    boardMounted,
    open,
    openPass,
    close,
    submit,
    dismiss,
  };
});
