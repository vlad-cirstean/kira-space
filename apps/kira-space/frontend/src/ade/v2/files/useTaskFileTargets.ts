import { computed } from 'vue';
import { useRepos } from '../../../repo/state/reposQueries';
import { useBoard } from '../queries';
import { branchTargetLabel } from './useTaskFiles';

export interface TaskFileTarget {
  branchId: string;
  repo: string;
  branch: string;
  worktree: string;
  /** The row has no worktree, so the repo's main worktree shows. */
  main: boolean;
  label: string;
}

export function useTaskFileTargets(taskId: () => string) {
  const board = useBoard();
  const repos = useRepos();
  const task = computed(() => board.data.value?.tasks.find((x) => x.id === taskId()));
  const repoLabel = (codeRepoId: string): string => {
    const r = repos.data.value?.repos.find((x) => x.codeRepoId === codeRepoId);
    return r ? r.nickname || r.name : codeRepoId;
  };
  const targets = computed<TaskFileTarget[]>(() => {
    const t = task.value;
    const branches = board.data.value?.branches ?? [];
    if (!t) return [];
    return t.branchIds
      .map((id) => branches.find((b) => b.id === id))
      .filter((b): b is NonNullable<typeof b> => b !== undefined)
      .map((b) => {
        const repo = repoLabel(b.codeRepoId);
        const main = b.worktree === '';
        return {
          branchId: b.id,
          repo,
          branch: b.name,
          worktree: b.worktree,
          main,
          label: branchTargetLabel({ repo, branch: b.name, main }),
        };
      });
  });
  return { task, targets };
}
