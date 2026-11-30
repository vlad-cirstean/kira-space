import { SELECTION_RING, SELECTION_ROW } from '@theme/bandClasses';

// Plan task list column tracks: every card head, branch row, span and history row shares them, so
// columns line up whatever the content. Widths go on wrapper cells, never on shared components.
export const TASK_LEAD = 'inline-flex w-6 shrink-0 justify-center';
/** Line 2 lead: the task status, at the title x. */
export const TASK_STATUS_CELL = 'flex w-20 shrink-0 min-w-0 items-center overflow-hidden';
export const TASK_ACTION_CELL = 'flex w-control shrink-0 items-center justify-center';
export const TASK_STEP_CELL = 'flex w-28 shrink-0 min-w-0 items-center gap-1 @lg:w-48';
/** Estimate: spans the branch rows' PR and tag slots, right-aligned to the card edge. */
export const TASK_TIME_CELL =
  'flex w-[calc(var(--spacing-control)*2+--spacing(1.5))] shrink-0 min-w-0 items-center justify-end overflow-hidden';
export const BRANCH_GRID =
  'grid min-w-0 flex-1 grid-cols-[--spacing(20)_minmax(0,1fr)_auto_var(--spacing-control)_var(--spacing-control)] items-center gap-x-1.5 gap-y-0.5';
export const SLOT = 'flex w-control shrink-0 items-center justify-center';
/** Row ground for a hover overlay: the card sets it, a hovered or selected row overrides it. */
export const GROUND_CARD = '[--row-ground:var(--color-chrome)]';
/** Card or span row edge: the 1px neutral border. Task colour lives in the head band only. */
export const TASK_EDGE = 'border border-border';
/** Selected card or span row: the shared selection ring. */
export const TASK_EDGE_SELECTED = SELECTION_RING;
/** Card head ground: the task band, lifted on hover. The card sets `--band` / `--band-hover`. */
export const GROUND_HEAD =
  'bg-(--row-ground) [--row-ground:var(--band)] hover:[--row-ground:var(--band-hover)]';
/** Selected card head: the hover band held. */
export const GROUND_HEAD_SELECTED = 'bg-(--row-ground) [--row-ground:var(--band-hover)]';
export const GROUND_ROW = 'bg-(--row-ground) hover:[--row-ground:var(--color-field)]';
/** Selected branch row in a card: the shared selection row. */
export const GROUND_SELECTED = SELECTION_ROW;
/** Hover actions laid over the end of the text cell: no reflow when they appear. */
export const HOVER_OVERLAY =
  'absolute inset-y-0 right-0 items-center gap-0.5 pl-4 bg-linear-to-r from-transparent via-(--row-ground) via-35% to-(--row-ground)';
