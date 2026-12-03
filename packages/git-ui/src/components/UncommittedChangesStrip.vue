<script setup lang="ts">
import TextTooltip from '@theme/components/TextTooltip.vue';
import { t } from '@theme/i18n';
/** Pinned working-tree strip outside SlickGrid's coordinates: a synthetic row would need index
 * mapping in ~25 places. A real `<button>`, never `role="status"`. */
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
  /** Activated by click; `App.vue` routes it to `WorkingDetailState.select(true)`. */
  select: [];
}>();

/** Bounded scan: HEAD is nearly always on the first page; unloaded, the strip shows no node glyph.
 */
const HEAD_SCAN_LIMIT = 200;

/** `GraphViewState.layout` is driven by `onPlanPublished`, not a ref; bumped per publish so
 * `headLane`/`headColor` recompute. */
const layoutTick = ref(0);
const unsubscribeLayout = props.graphView.onPlanPublished(() => {
  layoutTick.value++;
});
onBeforeUnmount(unsubscribeLayout);

const summary = computed(() => props.opsState.statusSummary.value);
const visible = computed(() => summary.value !== undefined && !summary.value.isClean);

const headRow = computed<number | undefined>(() => {
  // Depends on generation/loadedRows so a reset or new page rescans; `store`/`layout` are markRaw.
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
