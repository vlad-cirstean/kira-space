import { t } from '@theme/i18n';
import { useTaskAction } from '@workbench/behaviour/asyncAction';
import { storeToRefs } from 'pinia';
import { computed, ref } from 'vue';
import { useAuthStore } from './auth';
import { newIntentKey, useAdeWrites } from './useAdeWrites';
import type { PhoneTask } from './usePhoneBoard';

export type TaskIntent = 'back' | 'next' | 'start';

const currentStepId = (c: PhoneTask): string =>
  c.progress.finished ? 'done' : (c.progress.step?.id ?? c.task.entryStepId);

export function useTaskActions(card: () => PhoneTask) {
  const writes = useAdeWrites();
  const intent = ref<TaskIntent | null>(null);
  const surface = useTaskAction();
  const error = computed(() => surface.error.value ?? '');
  const notes = ref('');
  // Notes become the next agent's prompt: the server refuses them without agent input.
  const { permissions } = storeToRefs(useAuthStore());
  const canNote = computed(() => permissions.value.agentInput);
  let key = newIntentKey();

  const stepName = computed(() => card().progress.step?.name ?? '');
  /** Start maps to the same two calls as desktop; other actions stay desktop-only. */
  const startKind = computed<'run' | 'launch' | null>(() => {
    const kind = card().action?.kind;
    if (kind === 'run') return 'run';
    // Resume is desktop only; the phone's Start opens a new session.
    return kind === 'session' || kind === 'resume' ? 'launch' : null;
  });
  const busy = computed(
    () =>
      writes.setTaskStep.isPending.value ||
      writes.startRun.isPending.value ||
      writes.launchStep.isPending.value,
  );

  const dialog = computed(() => {
    const c = card();
    switch (intent.value) {
      case 'back':
        return {
          title: t('mobile.plan.moveBackConfirm.title'),
          text: t('mobile.plan.moveBackConfirm.body', {
            title: c.title,
            step: c.moves.prev?.name ?? '',
          }),
          confirmLabel: t('mobile.plan.moveBackConfirm.confirm'),
        };
      case 'next': {
        const done = c.moves.next?.name === 'Done';
        return {
          title: t(
            done ? 'mobile.plan.markDoneConfirm.title' : 'mobile.plan.moveForwardConfirm.title',
          ),
          text: t('mobile.plan.moveForwardConfirm.body', {
            title: c.title,
            step: c.moves.next?.name ?? '',
          }),
          confirmLabel: t(
            done ? 'mobile.plan.markDoneConfirm.confirm' : 'mobile.plan.moveForwardConfirm.confirm',
          ),
        };
      }
      case 'start':
        return {
          title: stepName.value
            ? t('mobile.plan.startConfirm.title', { step: stepName.value })
            : t('mobile.plan.startThisStepConfirm.title'),
          text: startText(c.title),
          confirmLabel: t('common.action.start.label'),
        };
      default:
        return { title: '', text: '', confirmLabel: '' };
    }
  });

  function startText(title: string): string {
    if (startKind.value === 'run') return t('mobile.plan.startRunConfirm.body', { title });
    return stepName.value
      ? t('mobile.plan.startSessionConfirm.body', { step: stepName.value })
      : t('mobile.plan.startThisStepSessionConfirm.body');
  }

  function ask(next: TaskIntent): void {
    surface.reset();
    notes.value = '';
    key = newIntentKey();
    intent.value = next;
  }

  function cancel(): void {
    intent.value = null;
  }

  async function confirm(): Promise<void> {
    const c = card();
    const from = currentStepId(c);
    await surface.run(async () => {
      if (intent.value === 'back' || intent.value === 'next') {
        const target = intent.value === 'back' ? c.moves.prev : c.moves.next;
        if (!target) return;
        await writes.setTaskStep.mutateAsync({
          taskId: c.task.id,
          fromStepId: from,
          stepId: target.id,
          key,
          ...(canNote.value && notes.value.trim() ? { notes: notes.value.trim() } : {}),
        });
      } else if (intent.value === 'start' && startKind.value === 'run') {
        await writes.startRun.mutateAsync({ taskId: c.task.id, fromStepId: from, key });
      } else if (intent.value === 'start' && startKind.value === 'launch') {
        await writes.launchStep.mutateAsync({ taskId: c.task.id, fromStepId: from, key });
      }
      intent.value = null;
    });
  }

  return { intent, error, notes, canNote, busy, dialog, startKind, ask, cancel, confirm };
}
