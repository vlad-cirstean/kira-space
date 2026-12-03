/** Binds `rowSvg.ts` to the SlickGrid graph column, replacing `columns.ts`'s sized empty `<svg>`
 * placeholder. */
import type { CommitRecord, CommitStore, RowPlan } from '@kira/git-core';
import type { Formatter } from 'slickgrid';
import type { EdgeSegment, LayoutStore } from './layoutStore.ts';
import { nodeKindFor } from './palette.ts';
import { buildRowSvg, isHeadDecoration, isStashRow, type RowSlice } from './rowSvg.ts';

/** Opt-in: a perf test sets `window.__kiraRowBuildSamplesMs` to an empty array before scrolling;
 * otherwise the cost is one property read. */
declare global {
  interface Window {
    __kiraRowBuildSamplesMs?: number[];
  }
}

/** Past `layout.rowCount` a row has text but no lanes: a `lane: undefined` slice drawn as
 * nothing; `laneCount` still sizes the cell. */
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
    // A placeholder has no single commit: `nodeKind` comes from the plan entry, never
    // `nodeKindFor`, and `isHead` is false.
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
    // Shares `isHeadDecoration` with `columns.ts`'s row-bold indicator: one source of truth.
    isHead: decoration.some(isHeadDecoration),
  };
}

/** Accessors are re-read per row, so a drag or plan rebuild never rebuilds this formatter; while
 * `layoutCurrent` is false no lanes draw, so a new plan never paints the previous layout. */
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
