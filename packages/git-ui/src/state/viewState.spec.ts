import { describe, expect, test } from 'bun:test';
import { compareNatural } from '@workbench/behaviour/match';
import {
  DEFAULT_COLUMN_WIDTHS,
  InMemoryViewStateStore,
  type PersistedViewState,
  parsePersistedViewState,
} from './viewState.ts';

/** A v8-shaped blob, matching `PersistedViewState`'s current fields exactly (adds
 *  `collapseBranches`). */
function v8Blob(overrides: Partial<PersistedViewState> = {}): PersistedViewState {
  return {
    version: 8,
    repoId: 'repo-1',
    loadedRows: 40,
    detailOpen: true,
    scrollRow: 3,
    selectedSha: 'abc1234',
    columnWidths: DEFAULT_COLUMN_WIDTHS,
    dateFormat: 'relative',
    detailWidth: 380,
    fileListMode: 'tree',
    searchCaseSensitive: false,
    searchWholeWord: false,
    searchRegex: false,
    searchScope: 'both',
    searchOpen: false,
    collapseBranches: true,
    ...overrides,
  };
}

/** A v7 blob, as older profiles still hold it. */
function v7Blob(): Record<string, unknown> {
  return {
    version: 7,
    repoId: 'repo-1',
    loadedRows: 40,
    detailOpen: true,
    scrollRow: 3,
    selectedSha: 'abc1234',
    columnWidths: DEFAULT_COLUMN_WIDTHS,
    dateFormat: 'relative',
    detailWidth: 380,
    fileListMode: 'tree',
    searchCaseSensitive: false,
    searchWholeWord: false,
    searchRegex: false,
    searchScope: 'both',
    searchOpen: false,
  };
}

/** A v6 blob (no `columnWidths.graph`), as older profiles still hold it. */
function v6Blob(): Record<string, unknown> {
  return {
    version: 6,
    repoId: 'repo-1',
    loadedRows: 40,
    detailOpen: true,
    scrollRow: 3,
    selectedSha: 'abc1234',
    columnWidths: { author: 140, date: 152 },
    dateFormat: 'relative',
    detailWidth: 380,
    fileListMode: 'tree',
    searchCaseSensitive: false,
    searchWholeWord: false,
    searchRegex: false,
    searchScope: 'both',
    searchOpen: false,
  };
}

/** A v5 blob, as older profiles still hold it. */
function v5Blob(): Record<string, unknown> {
  return {
    version: 5,
    repoId: 'repo-1',
    loadedRows: 40,
    detailOpen: true,
    scrollRow: 3,
    selectedSha: 'abc1234',
    columnWidths: { author: 140, date: 152 },
    dateFormat: 'relative',
    detailWidth: 380,
    fileListMode: 'tree',
    searchCaseSensitive: false,
    searchWholeWord: false,
    searchRegex: false,
    searchScope: 'both',
  };
}

/** A v4 blob (`columnWidths.sha` present), as older profiles still hold it. */
function v4Blob(): Record<string, unknown> {
  return {
    version: 4,
    repoId: 'repo-1',
    loadedRows: 40,
    detailOpen: true,
    scrollRow: 3,
    selectedSha: 'abc1234',
    columnWidths: { author: 140, date: 120, sha: 80 }, // G19's own pre-fix default, still in it
    dateFormat: 'relative',
    detailWidth: 380,
    fileListMode: 'tree',
    searchCaseSensitive: false,
    searchWholeWord: false,
    searchRegex: false,
    searchScope: 'both',
  };
}

describe('parsePersistedViewState — P93 §4.4 version 7 -> 8', () => {
  test('a v8 blob with collapseBranches round-trips exactly', () => {
    const blob = v8Blob();
    expect(parsePersistedViewState(blob)).toEqual(blob);
  });

  test('a v7 blob (no collapseBranches) is rejected whole, not partially applied', () => {
    // A v7 blob must be discarded entirely so the panel re-seeds collapseBranches from its default
    // rather than crashing on a missing field.
    expect(parsePersistedViewState(v7Blob())).toBeNull();
  });

  test('a v6 blob (no columnWidths.graph) is rejected whole, not partially applied', () => {
    // A v6 blob must be discarded entirely so the panel re-seeds columnWidths.graph rather than
    // crashing on a missing field.
    expect(parsePersistedViewState(v6Blob())).toBeNull();
  });

  test('a v5 blob (no searchOpen) is rejected whole, not partially applied', () => {
    expect(parsePersistedViewState(v5Blob())).toBeNull();
  });

  test('a v4 blob (with columnWidths.sha) is rejected whole, not partially applied', () => {
    expect(parsePersistedViewState(v4Blob())).toBeNull();
  });

  test('a v8 blob whose columnWidths carries a stray sha field is still accepted (extra fields are not checked)', () => {
    // isColumnWidthsShape only requires author/date/graph to be numbers; an extra field neither
    // breaks nor is handled.
    const blob = v8Blob({ columnWidths: { author: 140, date: 152, graph: 95, sha: 80 } as never });
    expect(parsePersistedViewState(blob)).not.toBeNull();
  });

  test('missing columnWidths.graph (v6-style incompleteness in a v8-labelled blob) is rejected', () => {
    const blob = { ...v8Blob(), columnWidths: { author: 140, date: 152 } };
    expect(parsePersistedViewState(blob)).toBeNull();
  });

  test('InMemoryViewStateStore round-trips a real v8 write through read()', () => {
    const store = new InMemoryViewStateStore();
    const blob = v8Blob({ scrollRow: 7 });
    store.write(blob);
    expect(store.read()).toEqual(blob);
  });

  test('InMemoryViewStateStore.setRaw with a v6 blob reads back null, exactly like real platform storage would', () => {
    const store = new InMemoryViewStateStore();
    store.setRaw(v6Blob());
    expect(store.read()).toBeNull();
  });

  // A v8 blob with non-default values for all four search toggles/scope survives read() unchanged.
  test('a v8 blob with non-default search toggles/scope round-trips exactly', () => {
    const blob = v8Blob({
      searchCaseSensitive: true,
      searchWholeWord: true,
      searchRegex: true,
      searchScope: 'refs',
    });
    expect(parsePersistedViewState(blob)).toEqual(blob);
    const store = new InMemoryViewStateStore();
    store.write(blob);
    expect(store.read()).toEqual(blob);
  });

  // G-UX: searchOpen round-trips like every other boolean field.
  test('a v8 blob with searchOpen: true round-trips exactly', () => {
    const blob = v8Blob({ searchOpen: true });
    expect(parsePersistedViewState(blob)).toEqual(blob);
  });

  // collapseBranches round-trips like every other boolean field.
  test('a v8 blob with collapseBranches: false round-trips exactly', () => {
    const blob = v8Blob({ collapseBranches: false });
    expect(parsePersistedViewState(blob)).toEqual(blob);
  });
});

describe('DEFAULT_COLUMN_WIDTHS — P92 item 1', () => {
  test('has a graph field, no sha field', () => {
    expect(Object.keys(DEFAULT_COLUMN_WIDTHS).sort(compareNatural)).toEqual([
      'author',
      'date',
      'graph',
    ]);
  });
});
