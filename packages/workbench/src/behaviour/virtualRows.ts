import { defaultRangeExtractor, type Range, useVirtualizer } from '@tanstack/vue-virtual';
import { useResizeObserver } from '@vueuse/core';
import { computed, type MaybeRefOrGetter, onMounted, type Ref, ref, watch } from 'vue';
import { useKeptScroll } from './viewState';

// Position-only; a parent binds these as the row's `class` and `cn()` resolves the conflict
// (`absolute` beats `relative`). Row backgrounds live on `stateClass`.
export const VIRTUAL_ROW_CLASS = 'absolute top-0 left-0 w-full';
export const STICKY_ROW_CLASS = 'absolute left-0 right-0 z-1';

// Windowing, scrollstate and scrollToIndex on @tanstack/vue-virtual at each call site, not a
// wrapper component.
export interface UseVirtualRowsOptions {
  count: () => number;
  rowHeight: () => number;
  /** Exact known heights, never measured, for rows whose height varies; falls back to uniform
   * `rowHeight`. */
  rowHeights?: () => readonly number[] | undefined;
  scrollElement: Ref<HTMLElement | null>;
  /** Rows rendered beyond the viewport per side; default 8. */
  overscan?: number | (() => number);
  /** Stays mounted outside the window so a focused row keeps focus while it scrolls away. */
  pinned?: () => number | null;
  /** Offset of the first row from the scroll element's content top. */
  scrollMargin?: () => number;
  /** View-state key: scroll survives an unmount. Null disables. */
  keepScroll?: MaybeRefOrGetter<string | null>;
}

export function useVirtualRows(opts: UseVirtualRowsOptions) {
  const virtualizer = useVirtualizer({
    get count() {
      return opts.count();
    },
    getScrollElement: () => opts.scrollElement.value,
    estimateSize: (index: number) => opts.rowHeights?.()?.[index] ?? opts.rowHeight(),
    get scrollMargin() {
      return opts.scrollMargin?.() ?? 0;
    },
    get overscan() {
      return typeof opts.overscan === 'function' ? opts.overscan() : (opts.overscan ?? 8);
    },
    get rangeExtractor() {
      const pin = opts.pinned?.();
      if (pin === undefined) return undefined;
      return (range: Range): number[] => {
        const indexes = defaultRangeExtractor(range);
        if (pin === null || pin < 0 || pin >= range.count || indexes.includes(pin)) return indexes;
        return [...indexes, pin].sort((a, b) => a - b);
      };
    },
  });

  // `estimateSize` is not one of virtual-core's memo deps: a height change at the same count never
  // re-measures, so rows overlap. Force it.
  watch([() => opts.rowHeight(), () => opts.rowHeights?.()], () => virtualizer.value.measure());

  const virtualItems = computed(() => virtualizer.value.getVirtualItems());
  const totalSize = computed(() => virtualizer.value.getTotalSize());
  if (opts.keepScroll) {
    useKeptScroll(opts.keepScroll, opts.scrollElement, { ready: () => totalSize.value > 0 });
  }

  // For callers needing raw scroll geometry (stickyBand.ts); no wrapper component is left to emit
  // `scrollstate`.
  const scrollTop = ref(0);
  const viewportHeight = ref(0);
  function onScroll(): void {
    scrollTop.value = opts.scrollElement.value?.scrollTop ?? 0;
  }
  onMounted(() => {
    viewportHeight.value = opts.scrollElement.value?.clientHeight ?? 0;
  });
  useResizeObserver(opts.scrollElement, ([entry]) => {
    if (entry) viewportHeight.value = entry.contentRect.height;
  });

  // Top-aligned if above the viewport, bottom-aligned if below, no-op if visible. `inset` keeps a
  // sticky band from occluding a top-aligned row.
  function scrollToIndex(index: number, inset = 0): void {
    const el = opts.scrollElement.value;
    if (!el) return;
    const heights = opts.rowHeights?.();
    const rowH = opts.rowHeight();
    let rowTop = (opts.scrollMargin?.() ?? 0) + index * rowH;
    if (heights) {
      rowTop = opts.scrollMargin?.() ?? 0;
      for (let i = 0; i < index; i++) rowTop += heights[i] ?? rowH;
    }
    const thisRowH = heights?.[index] ?? rowH;
    const rowBottom = rowTop + thisRowH;
    if (rowTop - inset < el.scrollTop) {
      el.scrollTop = rowTop - inset;
    } else if (rowBottom > el.scrollTop + el.clientHeight) {
      el.scrollTop = rowBottom - el.clientHeight;
    }
  }

  return {
    virtualizer,
    virtualItems,
    totalSize,
    scrollTop,
    viewportHeight,
    onScroll,
    scrollToIndex,
  };
}
