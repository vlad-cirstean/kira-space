/** A view is destroyed on a tab switch, so surviving state goes through a `ViewStateStore`.
 * Scroll and selection are stored by row/sha. A `version` mismatch discards the blob whole.
 * Never persisted: the open diff, selected file, `parentIndex`, query text (it would re-run
 * against a moved repo), expanded groups. */
import type { SearchScope } from '@kira/git-core';
import { DEFAULT_GRAPH_LANE_CAP, graphColumnWidth } from '../graph/geometry.ts';
import type { FileListMode } from './detail.ts';

export interface PersistedViewState {
  readonly version: 8;
  readonly repoId: string | null;
  readonly loadedRows: number;
  readonly detailOpen: boolean;
  /** A row index, not a pixel offset: a row survives a re-walk. */
  readonly scrollRow: number;
  readonly selectedSha: string | null;
  readonly columnWidths: ColumnWidths;
  readonly dateFormat: DateFormat;
  readonly detailWidth: number;
  readonly fileListMode: FileListMode;
  /** Persisted toggles; the query text is not. */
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

/** `date`'s 152 is the floor CommitGrid.vue's seed clamps up from: the 16-char absolute date
 * clipped at 120px. 95 = graphColumnWidth(6), a six-lane default. */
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

/** A non-current `version` is discarded whole: half-applied older state reproduces once per
 * upgrade. */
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

  /** Test-only: injects a raw (possibly invalid) value as if read from platform storage. */
  setRaw(raw: unknown): void {
    this.#raw = raw;
  }
}

/** `read()` answers `null`, `write()` discards: the review view persists nothing. */
export class NullViewStateStore implements ViewStateStore {
  read(): PersistedViewState | null {
    return null;
  }

  write(_state: PersistedViewState): void {
    // Deliberately discarded — see the class doc comment.
  }
}
