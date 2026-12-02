import { SlickHybridSelectionModel } from 'slickgrid';
import type { KiraSlickGrid } from './kiraSlickGrid';
import type { ScrollVelocityTracker } from './scrollVelocity';

// Shared SlickHybridSelectionModel construction and grid.velocity/lastScrollEventAt/scrollEventSeq
// wiring for SlickGridHost.vue and ConsoleSlickGrid.vue.

/** The gutter is the one rowSelectColumnIds entry (clicking it selects the row).
 *  enableMultiSelection: false is a parity choice: disjoint multi-cell selection has no consumer
 *  (Selection has no shape for it). showDragHandle: false: no Excel-style fill affordance. */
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

/** Wires the host's scroll-velocity sampler into the fields KiraSlickGrid's row-range override
 *  reads: `velocity`, `lastScrollEventAt` (chase quiescence gate) and `scrollEventSeq` (per-frame
 *  gate; the host's counter, not the tracker's). */
export function attachScrollProbes(
  grid: KiraSlickGrid,
  tracker: ScrollVelocityTracker,
  scrollEventSeq: () => number,
): void {
  grid.velocity = tracker.velocity;
  grid.lastScrollEventAt = () => tracker.lastScrollEventAt();
  grid.scrollEventSeq = scrollEventSeq;
}
