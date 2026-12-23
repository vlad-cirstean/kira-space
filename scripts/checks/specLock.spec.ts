import { describe, expect, test } from 'bun:test';
import { pendingAfter, reportMetrics, unlistedAdditions } from './gpuiPending';
import { countWebOnly, LOCK_PATH, type LockState, lockViolations, type SpecLock } from './specLock';

const FILE = 'apps/kira-space/tests/ui/a.spec.ts';
const head: SpecLock = {
  webOnly: 2,
  initial: { [FILE]: 'old' },
  files: { [FILE]: 'old' },
  rows: [],
};
const moved: SpecLock = {
  webOnly: 2,
  initial: { [FILE]: 'old' },
  files: { [FILE]: 'new' },
  rows: [{ path: FILE, old: 'old', new: 'new', reason: 'driver gap' }],
};
const state = (part: Partial<LockState>): LockState => ({
  lock: moved,
  head,
  current: { [FILE]: 'new' },
  webOnly: 2,
  staged: [LOCK_PATH, FILE],
  ...part,
});

describe('spec lock', () => {
  test('a change with its row passes, and no lock passes', () => {
    expect(lockViolations(state({}))).toEqual([]);
    expect(lockViolations(state({ lock: null, head: null }))).toEqual([]);
  });

  test.each<[string, Partial<LockState>]>([
    ['a changed byte without a row', { lock: head }],
    ['a new locked file', { current: { [FILE]: 'new', [`${FILE}x`]: 'z' } }],
    ['a moved id without a row', { lock: { ...moved, rows: [] } }],
    ['an empty reason', { lock: { ...moved, rows: [{ ...moved.rows[0]!, reason: ' ' }] } }],
    ['app code beside a row', { staged: [LOCK_PATH, FILE, 'apps/kira-space/main.go'] }],
    ['more @web tests', { webOnly: 3 }],
    ['a row that skips an id, with no HEAD', { head: null, lock: { ...moved, initial: {} } }],
    ['a rewritten id with no row and no HEAD', { head: null, lock: { ...moved, rows: [] } }],
    ['a deleted lock', { lock: null }],
  ])('catches %s', (_name, part) => {
    expect(lockViolations(state(part))).not.toEqual([]);
  });
});

test('@web counts tests, not tags', () => {
  const source = `
    test.describe('d', { tag: '@web' }, () => {
      test('a', async () => {});
      test('b', async () => {});
    });
    test('c @web', async () => {});
    test('d', { tag: ['@web-only', '@web/x'] }, async () => {});
  `;
  expect(countWebOnly([source])).toBe(3);
});

describe('pending list', () => {
  const run = reportMetrics({
    suites: [
      {
        title: 'a.spec.ts',
        suites: [
          {
            title: 'grid',
            specs: [
              { title: 'fails', tests: [{ status: 'unexpected' }] },
              { title: 'passes', tests: [{ status: 'expected' }] },
              { title: 'not run', tests: [{ status: 'skipped' }] },
            ],
          },
        ],
      },
    ],
  });

  test('keeps unreached keys unless the run was full', () => {
    const listed = { 'b.spec.ts › x': 1, 'a.spec.ts › grid › passes': 1 };
    expect(Object.keys(pendingAfter(listed, run, false)).sort()).toEqual([
      'a.spec.ts › grid › fails',
      'b.spec.ts › x',
    ]);
    expect(Object.keys(pendingAfter(listed, run, true))).toEqual(['a.spec.ts › grid › fails']);
  });

  test('a new key needs a row naming it or the count for its file', () => {
    const working = { 'a.spec.ts › grid › fails': 1 };
    const row = (reason: string) => [{ path: FILE, reason }];
    expect(unlistedAdditions({}, working, [])).toHaveLength(1);
    expect(unlistedAdditions({}, working, row('a driver gap'))).toHaveLength(1);
    expect(unlistedAdditions({}, working, row('11 pending'))).toHaveLength(1);
    expect(unlistedAdditions({}, working, row('1 pending: driver gap'))).toEqual([]);
    expect(unlistedAdditions({}, working, row('a.spec.ts › grid › fails'))).toEqual([]);
  });
});
