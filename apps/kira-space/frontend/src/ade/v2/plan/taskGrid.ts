// Plan task list column tracks shared by card head, branch row, span and history row so columns
// line up; widths go on wrapper cells.
export const TASK_KEY = 'shrink-0 whitespace-nowrap font-data text-kira-sm text-subtle';
export const TASK_LEAD = 'inline-flex w-6 shrink-0 justify-center';
/** Row ground for a hover overlay: the card sets it; a hovered or selected row overrides it. */
export const GROUND_CARD = '[--row-ground:var(--color-chrome)]';
/** 1px in the task colour (`--band`, set by `bandStyle`). */
export const TASK_EDGE = 'border border-(--band)';
/** The task band, lifted on hover. The card sets `--band` / `--band-hover`. */
export const GROUND_HEAD =
  'bg-(--row-ground) [--row-ground:var(--band)] hover:[--row-ground:var(--band-hover)]';
