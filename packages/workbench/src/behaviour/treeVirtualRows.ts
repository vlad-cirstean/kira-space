import { STICKY_MAX_ROWS, type StickyRowLike, stickyBand, stickyInsetFor } from '@theme/stickyBand';
import { computed, type MaybeRefOrGetter, type Ref } from 'vue';
import { useVirtualRows } from './virtualRows';

// The tree host's recipe (virtualization, pinned ancestor band, reveal-scroll) on useVirtualRows;
// stickyBand.ts stays a logic file.
export function useTreeVirtualRows<T extends StickyRowLike & { key: string }>(opts: {
  rows: () => readonly T[];
  rowHeight: () => number;
  scrollElement: Ref<HTMLElement | null>;
  keepScroll?: MaybeRefOrGetter<string | null>;
}) {
  const virtual = useVirtualRows({
    count: () => opts.rows().length,
    rowHeight: opts.rowHeight,
    scrollElement: opts.scrollElement,
    keepScroll: opts.keepScroll,
  });

  // Three rows, further clamped so a deliberately short panel never spends more of its own
  // height on the band than it has rows to spare.
  const stickyMaxRows = computed(() =>
    Math.max(
      0,
      Math.min(STICKY_MAX_ROWS, Math.floor(virtual.viewportHeight.value / opts.rowHeight()) - 2),
    ),
  );

  const band = computed(() =>
    stickyBand(opts.rows(), virtual.scrollTop.value, opts.rowHeight(), stickyMaxRows.value),
  );

  // Caller sets its pending-reveal key, waits a tick for rows to reflect expansion, then calls
  // this.
  async function revealKey(key: string): Promise<void> {
    await new Promise((resolve) => requestAnimationFrame(resolve));
    const rows = opts.rows();
    const index = rows.findIndex((row) => row.key === key);
    if (index < 0) return;
    const inset = stickyInsetFor(rows, index, opts.rowHeight(), stickyMaxRows.value);
    virtual.scrollToIndex(index, inset);
  }

  return { ...virtual, band, revealKey };
}
