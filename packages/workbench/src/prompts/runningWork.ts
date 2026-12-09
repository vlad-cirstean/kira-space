import type { RunningWork } from '@shared/domain/prompts';
import { joinList, t } from '@theme/i18n';

/** Count line of the quit and Stop all prompts, e.g. "3 agents and 1 script are running." */
export function runningWorkText(w: RunningWork): string {
  const total = w.agents + w.runs + w.scripts + w.other;
  if (total === 0) return t('common.runningWork.none.hint');
  const work = joinList([
    ...(w.agents ? [t('common.runningWork.agents.label', { count: w.agents })] : []),
    ...(w.runs ? [t('workbench.runningWork.runs.label', { count: w.runs })] : []),
    ...(w.scripts ? [t('workbench.runningWork.scripts.label', { count: w.scripts })] : []),
    ...(w.other ? [t('workbench.runningWork.other.label', { count: w.other })] : []),
  ]);
  // Verb agreement follows the item total, not the number of kinds.
  return t(
    total === 1 ? 'workbench.runningWork.single.body' : 'workbench.runningWork.multiple.body',
    { work },
  );
}
