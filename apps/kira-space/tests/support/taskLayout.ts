import { expect } from '@playwright/test';

// Task layout both surfaces assert: Main sections first, then Activity (notes, then task events).
/** A locator of either driver: Playwright's, or the desktop's native one. */
interface Box {
  boundingBox(): Promise<{ y: number } | null>;
}

/** Each locator is visible, and they sit top to bottom in the given order. */
export async function expectStackedInOrder<T extends Box>(
  boxes: T[],
  expectVisible: (box: T) => Promise<void>,
): Promise<void> {
  const tops: number[] = [];
  for (const box of boxes) {
    await expectVisible(box);
    tops.push((await box.boundingBox())?.y ?? -1);
  }
  expect(tops).toEqual([...tops].sort((a, b) => a - b));
}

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
