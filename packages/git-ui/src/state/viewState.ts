/**
 * A view is destroyed and recreated on a tab switch, so state that must survive goes through a `ViewStateStore`, not the JS heap. `PersistedViewState` is small, versioned and read back on mount to re-open `graph.stream` against the host's cached rows. Scroll and selection are stored by row/sha so they survive a re-walk.
 * A `version` mismatch discards the blob whole and the panel re-seeds from `DEFAULT_COLUMN_WIDTHS`.
 * Never persisted: the open diff, selected file, `parentIndex` (stale on restore), search query text (a remembered term would re-run against a moved repo), the per-group expanded set (session-only, `GraphOrderState`).
 */
import type { SearchScope } from '@kira/git-core';
import { DEFAULT_GRAPH_LANE_CAP, graphColumnWidth } from '../graph/geometry.ts';
import type { FileListMode } from './detail.ts';

export interface PersistedViewState {
  readonly version: 8;
  readonly repoId: string | null;
  readonly loadedRows: number;
  readonly detailOpen: boolean;
  /** A row index, not a pixel offset: a row survives a re-walk (`App.vue` re-resolves the scroll target as it does selection), a pixel offset does not. */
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
  /** The search row's open/closed state. */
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

/** Defaults sized for typical column content. Exported so every writer of a fresh `PersistedViewState` (first mount, dev-seed hook) uses the same numbers. */
// The absolute date format (16 chars) was clipped at 120px, so `date`'s 152 is the floor CommitGrid.vue's measured seed clamps up from. 95 = graphColumnWidth(6), a six-lane default, not `maxLanes`' twelve (173px): narrower panels start narrower.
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

/** Validates a raw value read from platform storage against `PersistedViewState`'s current shape. A non-current `version` is discarded whole, never partially applied: half-applied older state reproduces once per upgrade. Every `ViewStateStore` calls this. */
export function parsePersistedViewState(raw: unknown): PersistedViewState | null {
  return isPersistedViewStateShape(raw) ? raw : null;
}

/** The in-memory `ViewStateStore`; also a fake for `state/` unit tests. */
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

/** The review view's `ViewStateStore`: `read()` answers `null`, `write()` discards. The review view persists nothing; a named class keeps that greppable. */
export class NullViewStateStore implements ViewStateStore {
  read(): PersistedViewState | null {
    return null;
  }

  write(_state: PersistedViewState): void {
    // Deliberately discarded — see the class doc comment.
  }
}
