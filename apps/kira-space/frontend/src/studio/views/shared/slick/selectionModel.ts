import { SlickHybridSelectionModel } from 'slickgrid';
import type { KiraSlickGrid } from './kiraSlickGrid';
import type { ScrollVelocityTracker } from './scrollVelocity';

// Shared SlickHybridSelectionModel construction and grid.velocity/lastScrollEventAt/scrollEventSeq
// wiring for SlickGridHost.vue and ConsoleSlickGrid.vue.

/**
 * Gutter is the one rowSelectColumnIds entry (click selects the row). No multi-selection: Selection
 * cannot express disjoint cells. No drag handle: no fill affordance.
 */
export function createHybridSelectionModel(gutterField: string): SlickHybridSelectionModel {
  return new SlickHybridSelectionModel({
    selectionType: 'mixed',
    rowSelectColumnIds: [gutterField],
    selectActiveCell: true,
    selectActiveRow: true,
    dragToSelect: true,
    autoScrollWhenDrag: true,
    enableMultiSelection: false,
    showDragHandle: false,
  });
}

/**
 * Wires the host scroll-velocity sampler into the fields KiraSlickGrid reads: `velocity`,
 * `lastScrollEventAt`, `scrollEventSeq` (the host counter).
 */
export function attachScrollProbes(
  grid: KiraSlickGrid,
  tracker: ScrollVelocityTracker,
  scrollEventSeq: () => number,
): void {
  grid.velocity = tracker.velocity;
  grid.lastScrollEventAt = () => tracker.lastScrollEventAt();
  grid.scrollEventSeq = scrollEventSeq;
}
