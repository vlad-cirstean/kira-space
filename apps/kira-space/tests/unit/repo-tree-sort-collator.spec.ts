import { describe, expect, test } from 'bun:test';
import { dirRows, type FileTreeRowVm } from '../../frontend/src/ade/v2/files/fileTreeModel';

describe('C13-4: tree sort order after the Intl.Collator hoist', () => {
  test('directories before files, each case-insensitive/locale-collated', () => {
    const entries = [
      ['Banana.ts', false],
      ['apple.ts', false],
      ['zebra', true],
      ['Zebra', true], // distinct sibling: dirs keyed case-sensitively
      ['étude.ts', false],
      ['file10.ts', false],
      ['file2.ts', false],
      ['_hidden.ts', false],
      ['.env', false],
      ['Apple', true],
    ].map(([name, dir]) => ({ name: name as string, dir: dir as boolean }));
    const rows: FileTreeRowVm[] = [];
    dirRows({ '': entries }, new Set(), {}, rows);
    const topLevel = rows.filter((r) => r.depth === 0);

    // Directories (Apple/, zebra/, Zebra/) sort before files, and within each group names collate
    // case-insensitively.
    const dirNames = topLevel.filter((r) => r.isDir).map((r) => r.name);
    const fileNames = topLevel.filter((r) => !r.isDir).map((r) => r.name);
    expect(topLevel.findIndex((r) => r.isDir)).toBeLessThan(topLevel.findIndex((r) => !r.isDir));
    expect(dirNames).toEqual(
      [...dirNames].sort((a, b) => a.localeCompare(b, undefined, { sensitivity: 'base' })),
    );
    expect(fileNames).toEqual([
      '_hidden.ts',
      '.env',
      'apple.ts',
      'Banana.ts',
      'étude.ts',
      'file2.ts',
      'file10.ts',
    ]);
  });
});
