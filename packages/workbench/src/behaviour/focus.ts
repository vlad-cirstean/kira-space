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
