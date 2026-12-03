<script setup lang="ts">
import TextTooltip from '@theme/components/TextTooltip.vue';
import { t } from '@theme/i18n';
/**
 * A small pinned strip above the graph showing current working-tree changes, not a synthetic row inside
 * it. A GitLens-style in-line virtual row was rejected: "grid row index" and "store row index" are the
 * same untyped integer in ~25 places (`columns.ts`/`graphColumn.ts`/`layoutStore.ts`/`CommitGrid.vue`/
 * `state/selection.ts`/`App.vue`, including a persisted scroll-row), and inserting a row upstream of
 * real data would need an explicit grid-row<->store-row mapping everywhere. This sits outside
 * SlickGrid's coordinate space: a `flex-shrink: 0` sibling above `<CommitGrid>` in `App.vue`'s
 * flex-column `graph-region`.
 *
 * Data: `OpsState.statusSummary`, already reactive and refreshed on every `repo.changed`. Shown only
 * while `!isClean`.
 *
 * Alignment: a bounded scan of the first `HEAD_SCAN_LIMIT` loaded rows for the HEAD decoration (the
 * `isHeadDecoration` source `graphColumn.ts` also reads, so it never disagrees with the row the graph
 * bolds), then that row's lane via `GraphViewState.layout`, positioned with the `laneX` math of
 * `rowSvg.ts`/`geometry.ts`. The node glyph reuses `rowSvg.ts`'s stash shape (an unfilled dashed
 * lane-coloured ring): dashed reads as "not a real commit".
 *
 * A real `<button>`, not a `role="button"` div, so focus, `Enter`/`Space` and the accessible name come
 * from the platform. No `role="status"` on the outer element: a live-region role on an interactive
 * control is the wrong ARIA shape. `@click` emits `select`, which `App.vue` routes to
 * `WorkingDetailState.select(true)` (`working.detail`).
 */
import { rowVariants } from '@theme/lib/rowVariants';
import { cn } from '@theme/lib/utils';
import { computed, onBeforeUnmount, ref } from 'vue';
import { GEOMETRY } from '../graph/geometry.ts';
import { laneStrokeClass } from '../graph/palette.ts';
import { isHeadDecoration, laneX } from '../graph/rowSvg.ts';
import type { GraphViewState } from '../state/graphView.ts';
import type { OpsState } from '../state/ops.ts';

const props = defineProps<{
  graphView: GraphViewState;
  opsState: OpsState;
  /** The grid's user-set graph column width, so the strip's label lines up with its message
   *  column. */
  graphWidth: number;
}>();

const emit = defineEmits<{
  /** The strip was clicked/activated: `App.vue` routes this to `WorkingDetailState.select(true)`, like a
   *  stash row's click to `stashState.select(sha)`. */
  select: [];
}>();

/** Cheap: the checked-out branch's own HEAD decoration is essentially always within the first
 *  page of history (the newest commits) — a bounded scan, never a search over the whole loaded
 *  store. If HEAD has not loaded yet (a very deep, unusual case), the strip shows no node
 *  glyph until it does — see `headRow` below. */
const HEAD_SCAN_LIMIT = 200;

/** `GraphViewState.layout` is driven by `onPlanPublished` callbacks, not a reactive ref, so this is
 *  bumped on every publish: `headLane`/`headColor` recompute once a row's lane arrives, which can land
 *  a tick after the row's text. */
const layoutTick = ref(0);
const unsubscribeLayout = props.graphView.onPlanPublished(() => {
  layoutTick.value++;
});
onBeforeUnmount(unsubscribeLayout);

const summary = computed(() => props.opsState.statusSummary.value);
const visible = computed(() => summary.value !== undefined && !summary.value.isClean);

const headRow = computed<number | undefined>(() => {
  // Establishes a dependency on generation/loadedRows so a reset or a freshly streamed page
  // re-scans — `store`/`layout` themselves are markRaw and never trigger this computed on their
  // own (GraphViewState's own doc comment on why only the scalars are reactive).
  void props.graphView.generation.value;
  const currentPlan = props.graphView.plan.value;
  const limit = Math.min(props.graphView.loadedRows.value, HEAD_SCAN_LIMIT);
  const store = props.graphView.store;
  for (let row = 0; row < limit; row++) {
    if (store.decorationAt(row).some(isHeadDecoration)) {
      // `layout` is keyed by display row, not store row.
      const displayRow = currentPlan.displayRowOf(row);
      return displayRow >= 0 ? displayRow : undefined;
    }
  }
  return undefined;
});

const headLane = computed<number | undefined>(() => {
  void layoutTick.value;
  const row = headRow.value;
  if (row === undefined || !props.graphView.layoutCurrent) return undefined;
  const layout = props.graphView.layout;
  if (row >= layout.rowCount) return undefined;
  return layout.laneOf(row);
});

const headColor = computed<number | undefined>(() => {
  void layoutTick.value;
  const row = headRow.value;
  if (row === undefined || !props.graphView.layoutCurrent) return undefined;
  const layout = props.graphView.layout;
  if (row >= layout.rowCount) return undefined;
  return layout.colorOf(row);
});

const nodeCx = computed(() => (headLane.value !== undefined ? laneX(headLane.value) : undefined));
const laneClassName = computed(() =>
  headColor.value !== undefined ? laneStrokeClass(headColor.value) : undefined,
);
const dashArray = `${GEOMETRY.strokeWidth} ${GEOMETRY.strokeWidth}`;

const totalCount = computed(() => {
  const counts = summary.value?.counts;
  if (!counts) return 0;
  return counts.staged + counts.unstaged + counts.untracked + counts.unmerged;
});

const tooltipText = computed(() => {
  const s = summary.value;
  if (!s) return '';
  const lines = s.dirtyPaths.join('\n');
  return s.dirtyTruncated ? `${lines}\n…` : lines;
});
</script>

<template>
  <button
    v-if="visible"
    type="button"
    :class="
      cn(
        rowVariants({ layout: 'tree' }),
        'shrink-0 w-full min-h-0 h-graph-row-compact bg-bg text-inherit text-left',
      )
    "
    data-testid="uncommitted-strip"
    @click="emit('select')"
  >
    <div
      class="shrink-0 h-full flex items-center overflow-visible"
      :style="{ width: `${graphWidth}px` }"
    >
      <svg
        v-if="nodeCx !== undefined"
        class="overflow-visible"
        aria-hidden="true"
        :width="graphWidth"
        height="100%"
      >
        <circle
          :cx="nodeCx"
          cy="50%"
          :r="GEOMETRY.nodeRadius"
          :class="cn(laneClassName, 'fill-none')"
          :stroke-width="GEOMETRY.strokeWidth"
          :stroke-dasharray="dashArray"
        />
      </svg>
    </div>
    <TextTooltip :text="tooltipText">
      <span
        class="min-w-0 truncate text-muted-foreground text-graph-sm"
        data-testid="uncommitted-strip-label"
      >
        {{ t('git.strip.uncommittedCount.label', { count: totalCount }) }}
      </span>
    </TextTooltip>
  </button>
</template>
