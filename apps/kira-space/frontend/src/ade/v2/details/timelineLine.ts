import { t } from '@theme/i18n';
import { usePersistedState } from '@workbench/behaviour/persisted';
import type { Ref } from 'vue';
import type { TimelineActor, TimelineEvent } from '../wire';

export function actorLabel(a: TimelineActor): string {
  if (a.name) return a.name;
  if (a.role === 'orchestrator') return t('space.ade.orchestrator.badge.label');
  if (a.role === 'user') return t('common.picker.you.label');
  return t(`space.ade.timeline.actor.${a.role}.label`);
}

/** One line per event; the same text on desktop and phone. */
export function eventLine(e: TimelineEvent, statusName?: (id: string) => string): string {
  switch (e.kind) {
    case 'steps.set':
      if (e.step)
        return t('space.ade.timeline.kind.substepsSet.label', {
          step: e.step,
          names: (e.steps ?? []).map((s) => s.name).join(', '),
        });
      return t('space.ade.timeline.kind.stepsSet.label', {
        names: (e.steps ?? []).map((s) => s.name).join(', '),
      });
    case 'step.enter':
      return t('space.ade.timeline.kind.stepEnter.label', { step: e.step ?? '' });
    case 'step.finish':
      if (!e.step) return t('space.ade.timeline.kind.stepFinish.label');
      if (e.outcome === 'failed')
        return t('space.ade.timeline.kind.stepFailed.label', { step: e.step });
      if (e.outcome === 'skipped')
        return t('space.ade.timeline.kind.stepSkipped.label', { step: e.step });
      return t('space.ade.timeline.kind.stepDone.label', { step: e.step });
    case 'step.goto':
      return e.from
        ? t('space.ade.timeline.kind.stepGotoFrom.label', { from: e.from, to: e.to ?? '' })
        : t('space.ade.timeline.kind.stepGoto.label', { to: e.to ?? '' });
    case 'workflow.pick':
      return t('space.ade.timeline.kind.workflowPick.label', { workflow: e.workflow ?? '' });
    case 'status.set':
      return t('space.ade.timeline.kind.statusSet.label', {
        status: statusName?.(e.status ?? '') ?? e.status ?? '',
      });
    case 'message':
      return t('space.ade.timeline.kind.message.label', { to: e.to ?? '', text: e.text ?? '' });
  }
}

// One per-device key: desktop and phone share whether the timeline list is open.
export function useTimelineOpen(): Ref<boolean> {
  return usePersistedState('kira.ade.timeline.open', false);
}
