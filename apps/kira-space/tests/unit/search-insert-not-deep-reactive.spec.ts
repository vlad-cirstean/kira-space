import '@workbench/testing/unit/window';

import { describe, expect, test } from 'bun:test';
import { restoreAfterEach } from '@workbench/testing/unit/restoreAfterEach';
import { setActivePinia } from 'pinia';
import type { CodeSearchEvent, FileMatches } from '../../../../packages/shared/domain/repo';
import { pinia } from '../../frontend/src/state/pinia';

setActivePinia(pinia);

const { control } = await import('../../frontend/src/bridge/control');
restoreAfterEach(control);

const { useAdeFileSearchStore } = await import('../../frontend/src/ade/v2/files/state/fileSearch');
const searchStore = useAdeFileSearchStore();

function group(path: string): FileMatches {
  return {
    path,
    truncated: false,
    matches: [
      {
        line: 1,
        column: 1,
        endColumn: 5,
        preview: 'match',
        previewMatchStart: 0,
        previewMatchEnd: 4,
        truncatedStart: false,
        truncatedEnd: false,
      },
    ],
  };
}

describe('C14-1: state.files insertion stays off Vue deep reactivity at scale', () => {
  test('a 10,000-match streamed search completes without O(F^2) reactive-proxy cost', async () => {
    const branchId = 'search-perf-c14-1';
    let deliver: (event: CodeSearchEvent) => void = () => {};
    (control as unknown as { onCodeSearch: typeof control.onCodeSearch }).onCodeSearch = (cb) => {
      deliver = cb;
      return () => {};
    };
    (
      control as unknown as { adeTaskFilesSearch: typeof control.adeTaskFilesSearch }
    ).adeTaskFilesSearch = async () => ({ searchId: 'search-1' });

    searchStore.setSearchQuery(branchId, 'needle');
    await searchStore.startSearch(branchId);

    // Build 10,000 sorted paths, then deliver them shuffled across ~40 flush batches, matching the
    // real out-of-order streaming shape.
    const totalPaths = 10_000;
    const batchSize = 250;
    const paths: string[] = [];
    for (let i = 0; i < totalPaths; i++) paths.push(`src/dir${Math.floor(i / 20)}/file${i}.ts`);
    paths.sort();
    const shuffled = [...paths];
    let seed = 42;
    const rand = () => {
      seed = (seed * 1103515245 + 12345) & 0x7fffffff;
      return seed / 0x7fffffff;
    };
    for (let i = shuffled.length - 1; i > 0; i--) {
      const j = Math.floor(rand() * (i + 1));
      [shuffled[i], shuffled[j]] = [shuffled[j], shuffled[i]];
    }

    const started = performance.now();
    for (let start = 0; start < shuffled.length; start += batchSize) {
      const batch = shuffled.slice(start, start + batchSize).map(group);
      deliver({ searchId: 'search-1', seq: start, files: batch, done: false });
    }
    deliver({
      searchId: 'search-1',
      seq: paths.length,
      files: [],
      done: true,
      stats: {
        filesScanned: totalPaths,
        filesMatched: totalPaths,
        filesSkipped: 0,
        matches: totalPaths,
        truncated: false,
      },
      error: null,
    });
    const elapsedMs = performance.now() - started;

    // 5,000ms is a generous ceiling that still fails hard on a regression back to O(F^2) splicing,
    // without flaking on ordinary CI scheduling jitter for O(F) work over 10,000 elements.
    expect(elapsedMs).toBeLessThan(5_000);

    expect(searchStore.searchRunning(branchId)).toBe(false);
    const rows = searchStore.searchRows(branchId);
    // One file-header row + one match row per path, in sorted order.
    expect(rows.length).toBe(totalPaths * 2);
    expect(rows[0]).toMatchObject({ kind: 'file', path: paths[0] });
    expect(rows[rows.length - 1]).toMatchObject({ kind: 'match', path: paths[paths.length - 1] });

    searchStore.dropSearch(branchId);
  });
});
