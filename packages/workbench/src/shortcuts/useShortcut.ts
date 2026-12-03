import type { ShortcutId } from '@shared/domain/shortcuts';
import { useEventListener } from '@vueuse/core';
import { type MaybeRefOrGetter, toValue } from 'vue';
import { isEditableTarget } from '../behaviour/dom';
import { shortcutFor } from './keys';

interface ShortcutOptions {
  when?: MaybeRefOrGetter<boolean>;
  ignoreTextFields?: boolean;
  capture?: boolean;
}

/** Local keydown handler for a `SHORTCUTS` chord; skips IME and, with `ignoreTextFields`,
 * text fields. `capture` beats chords an embedded editor claims (Monaco Cmd+Enter). */
export function useShortcut(
  target: Parameters<typeof useEventListener>[0],
  ids: readonly ShortcutId[],
  handler: (id: ShortcutId, event: KeyboardEvent) => void,
  opts: ShortcutOptions = {},
): () => void {
  return useEventListener(target as Window, 'keydown', shortcutKeydown(ids, handler, opts), {
    capture: opts.capture,
  });
}

/** The same matcher as a plain keydown listener, for `@keydown` on one element (a dialog's content)
 *  so a chord reaches only the surface that holds focus, never another mounted copy. */
export function shortcutKeydown(
  ids: readonly ShortcutId[],
  handler: (id: ShortcutId, event: KeyboardEvent) => void,
  opts: ShortcutOptions = {},
): (e: KeyboardEvent) => void {
  return (e) => {
    if (e.isComposing || e.defaultPrevented) return;
    if (opts.when !== undefined && !toValue(opts.when)) return;
    const id = shortcutFor(e, ids);
    if (id === null) return;
    if (opts.ignoreTextFields && isEditableTarget(e.target)) return;
    e.preventDefault();
    handler(id, e);
  };
}
