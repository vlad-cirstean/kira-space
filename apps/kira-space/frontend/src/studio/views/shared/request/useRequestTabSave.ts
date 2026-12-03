export interface UseRequestTabSaveOptions<T> {
  tabId: () => string;
  incognito: () => boolean;
  itemId: () => string | null;
  /**
   * The tab's saved record, or null when unbound (fresh tab, or orphan: row deleted elsewhere).
   * Presence alone decides Save vs. Save as….
   */
  saved: () => unknown | null;
  /**
   * True while a restored tab's saved row is still fetching: `saved()` is null, and Save as...
   * would duplicate the row.
   */
  unresolved?: () => boolean;
  name: () => string;
  toSaved: () => T;
  save: (itemId: string, name: string, body: T) => unknown;
  openSaveDialog: (tabId: string, name: string, body: T) => void;
}

/**
 * onSave/onSaveAs pair of HttpRequestView.vue and GrpcRequestView.vue. An incognito tab has no
 * route into a persisting editor: both no-op.
 */
export function useRequestTabSave<T>(options: UseRequestTabSaveOptions<T>) {
  function onSave(): void {
    if (options.incognito()) return;
    // Still finding out whether this itemId is a saved row or an orphan: wait, never guess. Also
    // covers the api.save shortcut.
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
