// A plain mouse gives only deltaY, so an overflowing strip needs wheel-to-scroll translation. At
// the renderer root: workbench/ and views/ cannot import each other.

/** Translates a vertical wheel into horizontal scroll on an overflowing element; no-op when
 * not overflowing. Returns true when it consumed the event (caller preventDefaults). */
export function wheelToHorizontal(el: HTMLElement | null, e: WheelEvent): boolean {
  if (!el || e.deltaY === 0 || el.scrollWidth <= el.clientWidth) return false;
  el.scrollLeft += e.deltaY;
  return true;
}
