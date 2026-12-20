import { computed } from 'vue';
import { useBoard } from '../queries';
import { useTaskHue } from '../readQueries';
import { useRepoLabel } from '../useRepoLabel';
import type { ReviewWindowTarget } from '../wire';

export function useReviewContext(target: () => ReviewWindowTarget) {
  const board = useBoard();
  const labelOf = useRepoLabel();
  const task = computed(() => board.data.value?.tasks.find((t) => t.id === target().taskId));
  const branch = computed(() => board.data.value?.branches.find((b) => b.id === target().branchId));
  const repoLabel = computed(() => labelOf(target().codeRepoId));
  const hue = useTaskHue(() => target().taskId);
  return { task, branch, repoLabel, hue };
}
