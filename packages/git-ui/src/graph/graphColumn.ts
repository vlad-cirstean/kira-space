/**
 * Binds `rowSvg.ts` to the SlickGrid graph column, replacing `columns.ts`'s placeholder (an empty,
 * correctly sized `<svg>` so row height/width never jump once this formatter draws).
 */
import type { CommitRecord, CommitStore, RowPlan } from '@kira/git-core';
import type { Formatter } from 'slickgrid';
import type { EdgeSegment, LayoutStore } from './layoutStore.ts';
import { nodeKindFor } from './palette.ts';
import { buildRowSvg, isHeadDecoration, isStashRow, type RowSlice } from './rowSvg.ts';

/**
 * `rowBuildMs` (median + p99, recorded not gated) is "sampled inside the graph column's formatter":
 * this is that sample point. Opt-in: `tests/perf/graphUi.ts` sets `window.__kiraRowBuildSamplesMs`
 * to an empty array before scrolling and reads it back; otherwise the only added cost is one
 * property read below.
 */
declare global {
  interface Window {
    __kiraRowBuildSamplesMs?: number[];
  }
}

/** A row past `layout.rowCount` has text but no lanes yet (text lands before lanes): a
 *  `lane: undefined` slice, which `rowSvg.ts`'s `planNode`/`buildRowSvg` draw as nothing.
 *  `layout.laneCount` (the store's high-water mark, not per row) still sizes the cell so nothing
 *  jumps when layout arrives.
 *
 *  `row` is the display row (SlickGrid's indexing, what `layout` is keyed by). `store`, in arrival
 *  order, is read through `plan.storeRowAt(row)`. */
export function readSlice(
  layout: LayoutStore,
  store: CommitStore,
  plan: RowPlan,
  row: number,
  reusable: EdgeSegment[],
  layoutCurrent: boolean,
): RowSlice {
  if (!layoutCurrent || row >= layout.rowCount) {
    return {
      row,
      lane: undefined,
      color: 0,
      laneCount: layout.laneCount,
      nodeKind: 'commit',
      segments: reusable,
      segmentCount: 0,
      isHead: false,
    };
  }
  const entry = plan.entryAt(row);
  const segmentCount = layout.segmentsInRow(row, reusable);

  if (entry.kind === 'collapsed') {
    // A placeholder has no single commit's parent count or decorations to derive a
    // shape/HEAD state from — `nodeKind` comes straight from the plan entry, never `nodeKindFor`,
    // and `isHead` is always false (a placeholder is never the checked-out commit).
    return {
      row,
      lane: layout.laneOf(row),
      color: layout.colorOf(row),
      laneCount: layout.laneCount,
      nodeKind: 'collapsed',
      segments: reusable,
      segmentCount,
      isHead: false,
    };
  }

  const storeRow = entry.storeRow;
  const decoration = store.decorationAt(storeRow);
  return {
    row,
    lane: layout.laneOf(row),
    color: layout.colorOf(row),
    laneCount: layout.laneCount,
    nodeKind: nodeKindFor(store.parentsOf(storeRow).length, isStashRow(decoration)),
    segments: reusable,
    segmentCount,
    // The identical shape F1 found `columns.ts`'s own row-bold indicator already computes
    // — the single source of truth (`isHeadDecoration`), not a second heuristic.
    isHead: decoration.some(isHeadDecoration),
  };
}

/**
 * Builds the graph column's formatter. `reusable` is allocated once and refilled by
 * `LayoutStore.segmentsInRow` per call: a fresh array per row across tens of thousands of rendered
 * rows is the churn its contract avoids.
 *
 * `rowHeight` is per row (`grid.getRowHeight(row)`; decorated rows are taller). `compactRowHeight`
 * anchors the node on the subject line, `compactRowHeight / 2` above the row bottom.
 *
 * `columnWidth` is an accessor (`CommitGrid.vue` passes `() => widths.value.graph`), so a column
 * drag never rebuilds this formatter (as `DateFormatterContext`/`MessageSearchContext`) and rows
 * draw into the current width. `plan` (`() => graphView.plan.value`) is re-read per row: a plan
 * rebuild only needs the grid invalidated (`CommitGrid.vue`'s `plan` watcher). `layoutCurrent`
 * (`GraphViewState.layoutCurrent`) is an accessor too: while false no lanes draw, so a new plan
 * never paints the previous layout's.
 */
export function createGraphFormatter(
  layout: LayoutStore,
  store: CommitStore,
  plan: () => RowPlan,
  layoutCurrent: () => boolean,
  rowHeight: (row: number) => number,
  compactRowHeight: () => number,
  columnWidth: () => number,
): Formatter<CommitRecord> {
  const reusable: EdgeSegment[] = [];
  return (row) => {
    const wrapper = document.createElement('div');
    wrapper.className = 'block h-full w-full overflow-visible';
    const total = rowHeight(row);
    const nodeCenterY = total - compactRowHeight() / 2;
    const width = columnWidth();
    const samples = window.__kiraRowBuildSamplesMs;
    if (samples) {
      const start = performance.now();
      wrapper.appendChild(
        buildRowSvg(
          readSlice(layout, store, plan(), row, reusable, layoutCurrent()),
          total,
          nodeCenterY,
          width,
        ),
      );
      samples.push(performance.now() - start);
    } else {
      wrapper.appendChild(
        buildRowSvg(
          readSlice(layout, store, plan(), row, reusable, layoutCurrent()),
          total,
          nodeCenterY,
          width,
        ),
      );
    }
    return wrapper;
  };
}
