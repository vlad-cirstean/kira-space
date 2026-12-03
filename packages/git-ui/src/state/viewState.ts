/**
 * a view can be destroyed and recreated on a tab switch, so anything the UI needs
 * to survive that has to go through a `ViewStateStore` rather than live JS heap. `PersistedViewState` is that survivor — deliberately small, versioned, and, per
 * §5.4, read back on mount to re-open `graph.stream` against the host's still-cached rows.
 *
 * full list lands at P4 W5 (version 2): scroll position and selection survive a re-walk
 * because they are stored by row/sha rather than implied by `loadedRows` alone, and the column
 * layout (widths, date format, detail pane width) survives independently of any one repo.
 *
 * `docs/plans/P5.md` W11 (version 3) adds exactly one field, `fileListMode` — a user preference
 * about *how* files are browsed, the same kind of thing `dateFormat` already is. Deliberately
 * **not** added: the open diff, the selected file, or `parentIndex` — those are facts about one
 * commit at one moment, and restoring a stale one is own argument against a remembered
 * comparison base, applied here. `FileListMode` is imported from `state/detail.ts` rather than
 * redefined here — one alias, not two structurally-identical types drifting apart.
 *
 * `docs/plans/P11.md` W7 (version 4) adds four search toggles/scope. The query TEXT
 * itself is deliberately **not** persisted (judgment call 7 / hard part 7): a remembered search
 * term silently re-running against a repository that has since moved on is the same stale-state
 * argument as the diff/selected-file omission above, applied to search instead of the detail
 * pane. `SearchScope` is imported from `@kira/git-core`'s `search/query.ts` rather than
 * redefined here, same reasoning as `FileListMode`.
 *
 * G21 D5/D6a (version 5): `ColumnWidths` loses `sha` — the graph's own SHA column is gone,
 * so a persisted width for it is a shape that no longer exists, not an optional leftover to keep
 * accepting. This is also, deliberately, what makes G19's own date-column-width fix (F6's
 * "unreachable for every user who ran the app before G19") actually reach the users who reported
 * it: `parsePersistedViewState`'s own documented policy discards a `version` mismatch whole, so a
 * v4 blob with the narrower pre-G19 date default is rejected and the panel re-seeds from
 * `DEFAULT_COLUMN_WIDTHS` — if this bump were dropped, item 6 would still be unfixed.
 *
 * G-UX D9 (version 6): adds `searchOpen` — the graph search row's own open/closed state (item 9
 * moved it out of the always-rendered toolbar into a row toggled by `/`/`Ctrl+F`/the new
 * `Ctrl+Alt+F` keybinding), so whether it was left open survives a hide/reveal exactly like
 * `detailOpen` already does. The query text itself is still deliberately not persisted — see this
 * file's own v4 doc comment above.
 *
 * P92 item 1 (version 7): `ColumnWidths` gains `graph` — the graph column is now user-resizable,
 * not derived from lane count alone, so its width needs the same persistence every other column
 * width already gets. A v6 blob has no opinion on it, so the whole blob is discarded and the panel
 * re-seeds from `DEFAULT_COLUMN_WIDTHS`, same policy as every prior version bump above.
 *
 * P93 §4.4 (version 8): adds `collapseBranches` — the collapse-by-default toggle (§7,
 * `AppToolbar.vue`'s own `graph-collapse-toggle`), the same kind of view preference `searchOpen`
 * already is. Defaults to `true` on a fresh/discarded blob, per own "collapse by default"
 * decision — the per-group expanded set itself stays session-only (`GraphOrderState`, never
 * persisted here), so a v7 blob is discarded whole rather than partially reused, same policy as
 * every prior bump.
 */
import type { SearchScope } from '@kira/git-core';
import { DEFAULT_GRAPH_LANE_CAP, graphColumnWidth } from '../graph/geometry.ts';
import type { FileListMode } from './detail.ts';

export interface PersistedViewState {
  readonly version: 8;
  readonly repoId: string | null;
  readonly loadedRows: number;
  readonly detailOpen: boolean;
  /** A row index, not a pixel offset: a row survives a re-walk (renumbering aside — App.vue
   *  re-resolves the scroll target the same way it re-resolves selection), a pixel offset does
   *  not. */
  readonly scrollRow: number;
  readonly selectedSha: string | null;
  readonly columnWidths: ColumnWidths;
  readonly dateFormat: DateFormat;
  readonly detailWidth: number;
  readonly fileListMode: FileListMode;
  /** Toggles (persisted) — the query text itself is not; see the file doc comment. */
  readonly searchCaseSensitive: boolean;
  readonly searchWholeWord: boolean;
  readonly searchRegex: boolean;
  readonly searchScope: SearchScope;
  /** G-UX D9: the search row's own open/closed state — see the file doc comment's v6 entry. */
  readonly searchOpen: boolean;
  /** The collapse-by-default toggle — see the file doc comment's v8 entry. */
  readonly collapseBranches: boolean;
}

export interface ColumnWidths {
  readonly author: number;
  readonly date: number;
  readonly graph: number;
}

export type DateFormat = 'relative' | 'absolute';

/** The defaults — sized for the columns' typical content (an author name, a relative date string).
 *  Exported so every writer of a fresh
 *  `PersistedViewState` (a first-ever mount, a host's dev-seed hook) uses the same numbers rather
 *  than each inventing its own. */
// The absolute date format ("2024-03-14 09:41", 16 chars) was silently clipped at 120px with no
// overflow affordance. `sha` is gone (the SHA column itself is deleted); `date`'s own 152 is now
// only the *floor* CommitGrid.vue's measured seed (`dateFormat.ts`'s `measureAbsoluteDateWidth`)
// clamps up from — see that component's own `computeDateWidthSeed`.
// 95 = graphColumnWidth(6) — a six-lane default, not `maxLanes`' twelve (173px);
// narrower panels start narrower, a user drag is free to go wider.
export const DEFAULT_COLUMN_WIDTHS: ColumnWidths = {
  author: 140,
  date: 152,
  graph: graphColumnWidth(DEFAULT_GRAPH_LANE_CAP),
};
export const DEFAULT_DETAIL_WIDTH = 380;

export interface ViewStateStore {
  read(): PersistedViewState | null;
  write(state: PersistedViewState): void;
}

function isColumnWidthsShape(value: unknown): value is ColumnWidths {
  if (typeof value !== 'object' || value === null) return false;
  const record = value as Record<string, unknown>;
  return (
    typeof record.author === 'number' &&
    typeof record.date === 'number' &&
    typeof record.graph === 'number'
  );
}

function isPersistedViewStateShape(value: unknown): value is PersistedViewState {
  if (typeof value !== 'object' || value === null) return false;
  const record = value as Record<string, unknown>;
  return (
    record.version === 8 &&
    (typeof record.repoId === 'string' || record.repoId === null) &&
    typeof record.loadedRows === 'number' &&
    typeof record.detailOpen === 'boolean' &&
    typeof record.scrollRow === 'number' &&
    (typeof record.selectedSha === 'string' || record.selectedSha === null) &&
    isColumnWidthsShape(record.columnWidths) &&
    (record.dateFormat === 'relative' || record.dateFormat === 'absolute') &&
    typeof record.detailWidth === 'number' &&
    (record.fileListMode === 'tree' || record.fileListMode === 'flat') &&
    typeof record.searchCaseSensitive === 'boolean' &&
    typeof record.searchWholeWord === 'boolean' &&
    typeof record.searchRegex === 'boolean' &&
    (record.searchScope === 'commits' ||
      record.searchScope === 'refs' ||
      record.searchScope === 'both') &&
    typeof record.searchOpen === 'boolean' &&
    typeof record.collapseBranches === 'boolean'
  );
}

/**
 * Validates a raw value read back from platform storage against `PersistedViewState`'s
 * current shape. **A `version` that is not the current one is discarded whole, never
 * partially applied** — a v1 state (no scroll/selection/column fields) and a v3
 * state (no search fields) are both exactly such a mismatch, and a half-applied
 * older state is a bug that reproduces once per upgrade. Every concrete `ViewStateStore` (VS
 * Code's `getState`, this file's in-memory one) calls this rather than trusting its raw source.
 */
export function parsePersistedViewState(raw: unknown): PersistedViewState | null {
  return isPersistedViewStateShape(raw) ? raw : null;
}

/**
 * The in-memory `ViewStateStore` (§3.1 lists the interface here) — and a
 * convenient fake for `state/` unit tests, since it needs no platform API.
 */
export class InMemoryViewStateStore implements ViewStateStore {
  #raw: unknown = null;

  read(): PersistedViewState | null {
    return parsePersistedViewState(this.#raw);
  }

  write(state: PersistedViewState): void {
    this.#raw = state;
  }

  /** Test-only: injects a raw (possibly invalid or out-of-version) value as if it had come
   *  back from real platform storage, without going through `write`'s always-valid shape. */
  setRaw(raw: unknown): void {
    this.#raw = raw;
  }
}

/**
 * The review view's own `ViewStateStore`: `read()` always answers `null`,
 * `write()` discards whatever it is handed. The lifecycle is explicit that the review view
 * "persists no view state through `setState`, is not rehydrated from the host cache on reveal"
 * — a named class rather than an inline `{ read: () => null, write: () => {} }` literal at each
 * of its two call sites (`webview/main.ts`, `apps/harness/src/main.ts`) because "this view
 * persists nothing" is a design statement worth a name a reader can grep for, not an
 * implementation detail to infer from an object shape.
 */
export class NullViewStateStore implements ViewStateStore {
  read(): PersistedViewState | null {
    return null;
  }

  write(_state: PersistedViewState): void {
    // Deliberately discarded — see the class doc comment.
  }
}
