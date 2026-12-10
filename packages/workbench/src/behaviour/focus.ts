import { type MaybeElementRef, unrefElement, useFocus } from '@vueuse/core';
import { nextTick, onMounted, watch } from 'vue';

/** Scroll `el` into view, nearest edge by default: the one `scrollIntoView` recipe. */
export function revealElement(el: Element, opts: { block?: ScrollLogicalPosition } = {}): void {
  el.scrollIntoView({ block: opts.block ?? 'nearest', inline: 'nearest' });
}

/** Focus `target` (element or component instance) once mounted; `select` also selects an input's
 * text. `refocusOn` names a value whose every change focuses (and selects) again, for a form whose
 * content is replaced in place. */
export function useFocusOnMount(
  target: MaybeElementRef,
  opts: { select?: boolean; refocusOn?: () => unknown } = {},
): void {
  useFocus(target, { initialValue: true });
  const focusNow = (): void => {
    const el = unrefElement(target);
    if (!(el instanceof HTMLElement)) return;
    el.focus();
    if (opts.select && (el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement)) {
      el.select();
    }
  };
  if (opts.select) {
    onMounted(() =>
      nextTick().then(() => {
        const el = unrefElement(target);
        if (el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement) el.select();
      }),
    );
  }
  const { refocusOn } = opts;
  if (refocusOn) watch(refocusOn, () => nextTick().then(focusNow));
}

/** Remember the focused element on open; restore it on close if still in the document, else run
 * `fallback`. */
export function useFocusReturn(): {
  capture: () => void;
  restore: (fallback?: () => void) => void;
} {
  let invoker: HTMLElement | null = null;
  return {
    capture(): void {
      const active = document.activeElement;
      invoker = active instanceof HTMLElement && active !== document.body ? active : null;
    },
    restore(fallback): void {
      const target = invoker;
      invoker = null;
      if (target?.isConnected) target.focus();
      else fallback?.();
    },
  };
}
