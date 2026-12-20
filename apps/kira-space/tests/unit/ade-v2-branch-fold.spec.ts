import { describe, expect, test } from 'bun:test';
import {
  type FoldInput,
  foldBranchRows,
  keepShown,
} from '../../frontend/src/ade/v2/board/branchFold';
import { mkBranch } from './support/adeV2Fixtures';

const row = (id: string, depth = 0, o: Partial<FoldInput> = {}): FoldInput => ({
  id,
  depth,
  temp: false,
  keep: false,
  ...o,
});
const ids = (s: Set<string>): string[] => [...s].sort();

describe('foldBranchRows', () => {
  test('temp rows never fill free slots; hidden counts the rest', () => {
    const { shown, hidden } = foldBranchRows([row('a'), row('b', 0, { temp: true }), row('c')]);
    expect(ids(shown)).toEqual(['a', 'c']);
    expect(hidden).toBe(1);
  });

  test('a keep row shows past the cap, with its ancestors', () => {
    const rows = [
      row('a'),
      row('b', 1),
      row('c', 2),
      ...['d', 'e', 'f', 'g'].map((i) => row(i)),
      row('k', 0, { temp: true, keep: true }),
    ];
    const { shown } = foldBranchRows(rows, 1);
    expect(ids(shown)).toEqual(['k']);
    const nested = [row('p'), row('q', 1, { temp: true }), row('r', 2, { keep: true }), row('s')];
    expect(ids(foldBranchRows(nested, 2).shown)).toEqual(['p', 'q', 'r']);
  });

  test('a non-temp child of a temp parent shows its parent too', () => {
    const rows = [row('p', 0, { temp: true }), row('c', 1)];
    const { shown, hidden } = foldBranchRows(rows);
    expect(ids(shown)).toEqual(['c', 'p']);
    expect(hidden).toBe(0);
  });

  test('a row whose ancestors overflow the cap is skipped', () => {
    const rows = [row('a'), row('b', 1), row('c', 2), row('d')];
    const { shown } = foldBranchRows(rows, 2);
    expect(ids(shown)).toEqual(['a', 'b']);
  });

  test('all temp: the first row shows', () => {
    const { shown, hidden } = foldBranchRows([
      row('a', 0, { temp: true }),
      row('b', 0, { temp: true }),
    ]);
    expect(ids(shown)).toEqual(['a']);
    expect(hidden).toBe(1);
  });

  test('no rows: nothing hidden', () => {
    expect(foldBranchRows([]).hidden).toBe(0);
  });
});

describe('keepShown', () => {
  test('quiet row folds; each live signal keeps it', () => {
    const b = mkBranch({ id: 'x', taskId: 't' });
    expect(keepShown(b, false, false)).toBe(false);
    expect(keepShown(b, true, false)).toBe(true);
    expect(keepShown(b, false, true)).toBe(true);
    expect(keepShown({ ...b, rebaseInProgress: true }, false, false)).toBe(true);
    expect(keepShown({ ...b, worktreeOp: 'creating' }, false, false)).toBe(true);
    expect(keepShown({ ...b, worktreeError: 'boom' }, false, false)).toBe(true);
  });
});
