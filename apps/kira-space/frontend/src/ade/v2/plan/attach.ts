import { t } from '@theme/i18n';
import type { Branch } from '../wire';

/** How a branch row shows its attach state; `title` and `tip` are the tooltip. */
export interface AttachFact {
  state: 'detached' | 'shared';
  title: string;
  tip: string;
}

/** Detached: the branch's worktree is elsewhere now. Shared: another live row has the branch.
 * Neither shows nothing; `titleOf` names a task. */
export function attachOf(br: Branch, titleOf: (taskId: string) => string): AttachFact | null {
  const d = br.detached;
  if (d) {
    if (d.head)
      return {
        state: 'detached',
        title: t('space.ade.plan.branchRow.switched.label'),
        tip: t('space.ade.plan.branchRow.detachedSwitched.tooltip', {
          branch: br.name,
          head: d.head,
        }),
      };
    const vars = { branch: br.name, worktree: d.holder.worktree };
    switch (d.holder.kind) {
      case 'task':
        return {
          state: 'detached',
          title: t('space.ade.plan.branchRow.checkedOutElsewhere.label'),
          tip: t('space.ade.plan.branchRow.detachedTask.tooltip', {
            ...vars,
            task: titleOf(d.holder.taskId),
          }),
        };
      case 'main':
        return {
          state: 'detached',
          title: t('space.ade.plan.branchRow.checkedOutElsewhere.label'),
          tip: t('space.ade.plan.branchRow.detachedMain.tooltip', vars),
        };
      case 'other':
        return {
          state: 'detached',
          title: t('space.ade.plan.branchRow.checkedOutElsewhere.label'),
          tip: t('space.ade.plan.branchRow.detachedOther.tooltip', vars),
        };
      case 'none':
        return {
          state: 'detached',
          title: t('space.ade.plan.branchRow.checkedOutElsewhere.label'),
          tip: t('space.ade.plan.branchRow.detachedNone.tooltip', vars),
        };
    }
  }
  if (br.shared?.length && br.worktree !== '') {
    return {
      state: 'shared',
      title: t('space.ade.plan.branchRow.sharedTasks.label'),
      tip: t('space.ade.plan.branchRow.shared.tooltip', {
        tasks: br.shared.map((p) => titleOf(p.taskId)).join(', '),
      }),
    };
  }
  return null;
}
