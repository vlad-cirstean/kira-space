import type { Task } from '../wire';
import { type BranchGraph, buildBranchGraph, type GraphInput } from './branchGraph';
import {
  type AdePlanSettings,
  buildCalendar,
  type Calendar,
  isoToOffset,
  LATER,
  parseEst,
  spanDays,
} from './calendar';
import { shelfOf } from './shelf';

export interface TimelineEntry {
  taskId: string;
  kind: Task['kind'];
  /** `LATER` when undated (shelved). */
  day: number;
  /** Merge day (last working day of the span). */
  end: number;
  days: number[];
  span: number;
  /** 999 when absent. */
  pos: number;
  est: { hours: number; days: number } | null;
  done: boolean;
}

/** Done when every branch of the task's own kind merged into main. */
function isDoneTask(t: Task, graph: BranchGraph, kind: 'mine' | 'review' = 'mine'): boolean {
  const own = t.branchIds.filter((id) => graph.byBranch.get(id)?.kind === kind);
  return own.length > 0 && own.every((id) => graph.byBranch.get(id)?.mergedIntoMain === true);
}

/** Sorted by (merge day, start day, plan position). */
function buildMineEntries(
  board: GraphInput,
  settings: AdePlanSettings,
  today: string,
  graph: BranchGraph,
  cal: Calendar,
): TimelineEntry[] {
  const out: TimelineEntry[] = [];
  for (const t of board.tasks) {
    const iso = board.plan.day[t.id];
    const review = t.kind === 'review';
    const day = iso === undefined ? LATER : isoToOffset(today, iso);
    const p = board.plan.order.indexOf(t.id);
    const est = parseEst(t.est, settings.workdayHours, settings.spanDayShare);
    const span = day === LATER ? 1 : (est?.days ?? 1);
    const days = day === LATER ? [LATER] : spanDays(cal, day, span);
    out.push({
      taskId: t.id,
      kind: t.kind,
      day,
      end: days.at(-1) as number,
      days,
      span,
      pos: p < 0 ? 999 : p,
      est,
      done: isDoneTask(t, graph, review ? 'review' : 'mine'),
    });
  }
  return out.sort((a, b) => a.end - b.end || a.day - b.day || a.pos - b.pos);
}

export interface PlanSequence {
  seq: TimelineEntry[];
  mineAll: TimelineEntry[];
  graph: BranchGraph;
  cal: Calendar;
}

/** Before the first-10 cap and the repo filter. */
export function planSequence(
  board: GraphInput,
  settings: AdePlanSettings,
  today: string,
): PlanSequence {
  const graph = buildBranchGraph(board);
  const cal = buildCalendar(today, settings);
  const mineAll = buildMineEntries(board, settings, today, graph, cal);
  // Shelved tasks (Later, Backlog) leave the Plan sequence but keep a panel and menu entry.
  const onPlan = (e: TimelineEntry): boolean => shelfOf(board, e.taskId) === 'plan';
  const mine = mineAll.filter(onPlan);
  return { seq: mine, mineAll, graph, cal };
}
