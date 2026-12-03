export interface UseRequestTabSaveOptions<T> {
  tabId: () => string;
  incognito: () => boolean;
  itemId: () => string | null;
  /** The tab's own currently-saved record, or null when it isn't bound to one (a fresh tab, or
   *  D14's orphan case — a row deleted in this window or another). Presence alone decides Save vs.
   *  Save as…, its own content is never read here. */
  saved: () => unknown | null;
  /** True while a restored tab's saved row is still being fetched (itemId set, no cache entry, not confirmed
   *  orphaned). `saved()` is null for this and for a deleted row; without this, Save routed to Save as... and created
   *  a duplicate row. Optional. */
  unresolved?: () => boolean;
  name: () => string;
  toSaved: () => T;
  save: (itemId: string, name: string, body: T) => unknown;
  openSaveDialog: (tabId: string, name: string, body: T) => void;
}

/** HttpRequestView.vue's and GrpcRequestView.vue's own onSave/onSaveAs pair — byte-identical apart
 *  from which store method/converter each calls. An incognito tab has no route into a persisting
 *  editor — both no-op. */
export function useRequestTabSave<T>(options: UseRequestTabSaveOptions<T>) {
  function onSave(): void {
    if (options.incognito()) return;
    // P108 F4: still finding out whether this itemId is a genuinely saved row or an orphan —
    // wait rather than guessing (the UI disables the Save button for the same reason, but this
    // guard also covers the api.save command/shortcut, which the disabled attribute doesn't).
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
