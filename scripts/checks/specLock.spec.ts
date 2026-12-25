import { describe, expect, test } from 'bun:test';
import { pendingAfter, reportMetrics, resolved, unlistedAdditions } from './gpuiPending';
import { countTagged, LOCK_PATH, type LockState, lockViolations, type SpecLock } from './specLock';

const FILE = 'apps/kira-space/tests/ui/a.spec.ts';
const row = (old: string, next: string, reason = 'driver gap') => ({
  path: FILE,
  old,
  new: next,
  reason,
});
const head: SpecLock = { p961: { webOnly: 2, initial: { [FILE]: 'old' }, rows: [] } };
const moved: SpecLock = { ...head, a: { rows: [row('old', 'new')] } };
const state = (part: Partial<LockState>): LockState => ({
  lock: moved,
  head,
  current: { [FILE]: 'new' },
  webOnly: 2,
  desktopOnly: 0,
  bothTags: 0,
  staged: [`${LOCK_PATH}/a.json`, FILE],
  ...part,
});

describe('spec lock', () => {
  test('a change with its row passes, and no lock passes', () => {
    expect(lockViolations(state({}))).toEqual([]);
    expect(lockViolations(state({ lock: null, head: null }))).toEqual([]);
  });

  test('rows of one path chain across stream files in any order', () => {
    const lock = { ...head, a: { rows: [row('mid', 'new')] }, b: { rows: [row('old', 'mid')] } };
    expect(lockViolations(state({ lock }))).toEqual([]);
  });

  test.each<[string, Partial<LockState>]>([
    ['a changed byte without a row', { lock: head }],
    ['a new locked file', { current: { [FILE]: 'new', [`${FILE}x`]: 'z' } }],
    [
      'two streams changing one file from one id',
      {
        lock: { ...moved, b: { rows: [row('old', 'other')] } },
      },
    ],
    ['an empty reason', { lock: { ...head, a: { rows: [row('old', 'new', ' ')] } } }],
    ['app code beside a row', { staged: [`${LOCK_PATH}/a.json`, 'apps/kira-space/main.go'] }],
    ['more @web tests', { webOnly: 3 }],
    ['an undeclared @desktop test', { desktopOnly: 1 }],
    ['a test tagged both ways', { bothTags: 1 }],
    ['@web back above a drop', { lock: { ...moved, a: { ...moved.a!, webOnlyDropped: 1 } } }],
    [
      'a row that skips an id, with no HEAD',
      {
        head: null,
        lock: { ...head, a: { rows: [row('mid', 'new')] } },
      },
    ],
    ['a removed row', { head: moved, lock: head, current: { [FILE]: 'old' } }],
    [
      'rewritten first ids',
      {
        lock: { p961: { webOnly: 2, initial: { [FILE]: 'new' }, rows: [] } },
      },
    ],
    ['a second file with first ids', { lock: { ...moved, a: { ...moved.a!, initial: {} } } }],
    ['a deleted lock', { lock: null }],
  ])('catches %s', (_name, part) => {
    expect(lockViolations(state(part))).not.toEqual([]);
  });
});

test('tags count tests, not tags', () => {
  const source = `
    test.describe('d', { tag: '@web' }, () => {
      test('a', async () => {});
      test('b @desktop', async () => {});
    });
    test('c @web', async () => {});
    test('d', { tag: ['@web-only', '@web/x'] }, async () => {});
  `;
  expect(countTagged([source])).toEqual({ web: 3, desktop: 1, both: 1 });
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

  test('a conflict keeps only the keys both sides list', () => {
    expect(resolved({ a: 1, b: 1 }, { b: 1, c: 1 })).toEqual({ b: 1 });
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
