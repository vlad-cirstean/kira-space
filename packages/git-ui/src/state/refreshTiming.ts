/** The graph follows the `repo.changed`/`refsChanged` watcher pipeline like other state classes.
 *  `RefreshButton.vue`'s pending-change dot remains as the backup for the cases below that deliberately do not
 *  auto-refresh. */
export const AUTO_REFRESH_COALESCE_MS = 250; // on top of the server's own 200ms leading-window debounce
export const AUTO_REFRESH_MIN_GAP_MS = 1000; // a `git fetch --prune` storm must not re-walk continuously
