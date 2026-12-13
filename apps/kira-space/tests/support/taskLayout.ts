// Task layout both surfaces assert: Main sections first, then Activity (notes, then task events).
export const ACTIVITY_LABEL = 'Activity';
/** Synthesized timeline event types hidden until Show all; the phone lists none. */
export const HIDDEN_UNTIL_SHOW_ALL = ['branch'] as const;
/** Main sections, top to bottom, by testid. */
export const MAIN = {
  desktop: ['ade-task-steps', 'ade-main-fields', 'ade-links'],
  phone: ['ade-task-steps', 'task-facts', 'plan-branches'],
} as const;
/** Activity content, top to bottom, by testid. */
export const ACTIVITY = {
  desktop: ['ade-task-chain'],
  phone: ['task-notes', 'task-timeline'],
} as const;
