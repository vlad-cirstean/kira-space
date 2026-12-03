export interface UseRequestTabSaveOptions<T> {
  tabId: () => string;
  incognito: () => boolean;
  itemId: () => string | null;
  /** The tab's saved record, or null when unbound (a fresh tab, or an orphan: a row deleted elsewhere). Presence alone decides Save vs. Save as…; content is never read. */
  saved: () => unknown | null;
  /** True while a restored tab's saved row is still being fetched (itemId set, no cache entry, not confirmed orphaned): `saved()` is null
   * here and for a deleted row, and Save routed to Save as... created a duplicate row. */
  unresolved?: () => boolean;
  name: () => string;
  toSaved: () => T;
  save: (itemId: string, name: string, body: T) => unknown;
  openSaveDialog: (tabId: string, name: string, body: T) => void;
}

/** HttpRequestView.vue's and GrpcRequestView.vue's onSave/onSaveAs pair, identical apart from the store method/converter.
 * An incognito tab has no route into a persisting editor: both no-op. */
export function useRequestTabSave<T>(options: UseRequestTabSaveOptions<T>) {
  function onSave(): void {
    if (options.incognito()) return;
    // Still finding out whether this itemId is a saved row or an orphan: wait rather than guess. Also covers the api.save command/shortcut, which the disabled Save button does not.
    if (options.unresolved?.()) return;
    const itemId = options.itemId();
    if (!itemId || options.saved() === null) {
      onSaveAs();
      return;
    }
    void options.save(itemId, options.name(), options.toSaved());
  }

  function onSaveAs(): void {
    if (options.incognito()) return;
    options.openSaveDialog(options.tabId(), options.name(), options.toSaved());
  }

  return { onSave, onSaveAs };
}
