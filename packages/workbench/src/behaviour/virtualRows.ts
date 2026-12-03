import { defaultRangeExtractor, type Range, useVirtualizer } from '@tanstack/vue-virtual';
import { useResizeObserver } from '@vueuse/core';
import { computed, type MaybeRefOrGetter, onMounted, type Ref, ref, watch } from 'vue';
import { useKeptScroll } from './viewState';

// The consuming files' scoped `.virtual-row`/`.sticky-row` copies were restored after base.css's shared `@utility` was reverted: an unlayered scoped rule is required to beat a row's unlayered `.tree-row { position: relative }`, which a Tailwind-layered `@utility` always loses.
// Now that every row's own `position: relative` is dropped for a plain `relative` utility merged through `cn()`/`tailwind-merge`, a parent can bind these two literal strings as the row's `class`: `cn()` resolves the position conflict (`absolute` beats `relative`), and a plain `<div>` row has none. The sticky row's background (`bg-bg`) lives on the row's `stateClass`, never here, so this stays position-only.
export const VIRTUAL_ROW_CLASS = 'absolute top-0 left-0 w-full';
export const STICKY_ROW_CLASS = 'absolute left-0 right-0 z-1';

// The shared virtual-list *behaviour* (windowing, scrollstate, scrollToIndex) on @tanstack/vue-virtual at each call site, not a wrapper component; the scroll container and row markup stay in each caller's template.
export interface UseVirtualRowsOptions {
  count: () => number;
  rowHeight: () => number;
  /** Exact per-row heights, already known (never measured): VirtualList's `rowHeights` escape hatch for rows whose height varies (a document's collapsed head vs. expanded body). Falls back to the uniform `rowHeight` when absent or an index has none. */
  rowHeights?: () => readonly number[] | undefined;
  scrollElement: Ref<HTMLElement | null>;
  /** Rows rendered beyond the viewport on each side; a getter lets a caller size it from row heights. Default 8. */
  overscan?: number | (() => number);
  /** An index that stays mounted outside the window, so a focused row keeps focus while it scrolls away. */
  pinned?: () => number | null;
  /** Offset of the first row from the scroll element's content top, when other content sits above the list. */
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

  // `estimateSize` is not one of virtual-core's memo deps (only `count` and those in `Virtualizer#maybeNotify`): a row-height change with the same count (a document row expanding, the row-density toggle) never re-triggers a measure, so rows overlap until the count changes. Force it on either input changing.
  watch([() => opts.rowHeight(), () => opts.rowHeights?.()], () => virtualizer.value.measure());

  const virtualItems = computed(() => virtualizer.value.getVirtualItems());
  const totalSize = computed(() => virtualizer.value.getTotalSize());
  if (opts.keepScroll) {
    useKeptScroll(opts.keepScroll, opts.scrollElement, { ready: () => totalSize.value > 0 });
  }

  // Published for callers that need raw scroll geometry (the sticky band's stickyBand.ts): VirtualList's `scrollstate` emit as refs, since no wrapper component is left to emit it.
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

  // Scrolls just enough to bring `index` into view: top-aligned if above the viewport, bottom-aligned if below, a no-op if visible. `inset` keeps that many px clear above a top-aligned row so a caller's sticky band does not occlude it. Ported verbatim from VirtualList.vue's scrollToIndex.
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
