import { computed } from 'vue';
import { taskTitle } from '../board/labels';
import { useBoard } from '../readQueries';

/** Board task behind a task window and its title; empty for an archived or unknown task. */
export function useTaskWindowTitle(taskId: () => string | null | undefined) {
  const board = useBoard();
  const task = computed(() => board.data.value?.tasks.find((x) => x.id === taskId()));
  const title = computed(() => {
    const tk = task.value;
    if (!tk) return '';
    const first = board.data.value?.branches.find((b) => b.id === tk.branchIds[0]);
    return taskTitle(tk, first, '');
  });
  return { task, title, loading: computed(() => board.isPending.value) };
}
