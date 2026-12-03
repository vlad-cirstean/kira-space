import { unrefElement, useEventListener, watchDebounced } from '@vueuse/core';
import { computed, type Ref } from 'vue';
import { TIMING } from './timing';

/** Find bar keys (Enter, Shift+Enter, Escape; IME-safe) and query debounce, caught in
 * capture on `root`: `SearchField` swallows Esc to clear, a find bar closes on the first. */
export function useFindBar(opts: {
  root: Ref<unknown>;
  query: Ref<string>;
  onQuery: (query: string) => void;
  next: () => void;
  prev: () => void;
  close: () => void;
}): void {
  watchDebounced(opts.query, (query) => opts.onQuery(query), { debounce: TIMING.search });
  useEventListener(
    computed(() => unrefElement(opts.root as never)),
    'keydown',
    (e: KeyboardEvent) => {
      if (e.isComposing) return;
      if (e.key === 'Escape') {
        e.preventDefault();
        opts.close();
      } else if (e.key === 'Enter') {
        e.preventDefault();
        if (e.shiftKey) opts.prev();
        else opts.next();
      }
    },
    { capture: true },
  );
}
