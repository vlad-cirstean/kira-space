import { type MaybeElementRef, unrefElement, useFocus } from '@vueuse/core';
import { nextTick, onMounted } from 'vue';

/** Scroll `el` into view, nearest edge by default: the one `scrollIntoView` recipe. */
export function revealElement(el: Element, opts: { block?: ScrollLogicalPosition } = {}): void {
  el.scrollIntoView({ block: opts.block ?? 'nearest', inline: 'nearest' });
}

/** Focus `target` (element or component instance) once mounted; `select` also selects an input's
 * text. */
export function useFocusOnMount(target: MaybeElementRef, opts: { select?: boolean } = {}): void {
  useFocus(target, { initialValue: true });
  if (!opts.select) return;
  onMounted(() =>
    nextTick().then(() => {
      const el = unrefElement(target);
      if (el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement) el.select();
    }),
  );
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
