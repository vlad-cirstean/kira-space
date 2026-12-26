import { adeBoard, padTasks } from '../../ui/support/adeV2';

/** A board of `tasks` tasks, `tag` on the first title: a real push changes one task too. */
export function pushBoard(tasks: number, tag: string) {
  return adeBoard((b) => {
    padTasks(b, tasks);
    b.tasks[0].title = `${String(b.tasks[0].title)} ${tag}`;
  });
}
