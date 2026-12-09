import { fireAndForget } from '@workbench/bridge/fireAndForget';
import { control } from '../../../bridge/control';
import { useMarkTrackedSeen } from '../updates/queries';
import { useTaskUpdates } from '../updates/useTaskUpdates';

export function useOpenBranchPr() {
  const { pending, markArgs } = useTaskUpdates();
  const markSeen = useMarkTrackedSeen();

  function open(taskId: string, branchId: string, url: string): void {
    const itemKey = `cr:${branchId}`;
    if (pending(taskId, itemKey)) markSeen.mutate(markArgs(taskId, [itemKey]));
    fireAndForget(control.openExternal(url), 'ade.branch');
  }

  return { open };
}
