// A plain mouse gives only deltaY, so overflowing strips need wheel translation. Lives at the
// renderer root: workbench/ and views/ cannot import each other.

/** Translates a vertical wheel into horizontal scroll on an overflowing element; true when it
 * consumed the event (caller preventDefaults). */
export function wheelToHorizontal(el: HTMLElement | null, e: WheelEvent): boolean {
  if (!el || e.deltaY === 0 || el.scrollWidth <= el.clientWidth) return false;
  el.scrollLeft += e.deltaY;
  return true;
}
