import { adeBoard, padTasks } from '../../ui/support/adeV2';

/** A board of `tasks` tasks whose first title carries `tag`: a push changes one task, as a real one does. */
export function pushBoard(tasks: number, tag: string) {
  return adeBoard((b) => {
    padTasks(b, tasks);
    b.tasks[0].title = `${String(b.tasks[0].title)} ${tag}`;
  });
}
