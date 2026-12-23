#!/usr/bin/env bun
/**
 * The UI specs and their harness are locked by git blob id (ids, not a commit: a squash merge drops
 * chapter commits). A change needs a row with a reason, and its commit touches nothing else.
 * Without a lock file the check passes.
 *
 * bun scripts/checks/specLock.ts            check
 * bun scripts/checks/specLock.ts --write    first lock
 * bun scripts/checks/specLock.ts --row <reason>   lock every changed file, one row each
 */
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { git, gitOk, ROOT, readJson, writeJson } from '../dedup/config';

export const LOCK_PATH = 'scripts/checks/baselines/spec-lock.json';
export const PENDING_PATH = 'scripts/checks/baselines/gpui-pending.json';

const LOCKED = [
  'apps/kira-space/tests/ui/',
  'apps/kira-space/tests/contract/',
  'packages/workbench/src/testing/ui/',
  'apps/kira-space-gpui/crates/kira-testhost/',
  'apps/kira-space-gpui/crates/kira-ui/src/mark',
];

export const isLocked = (path: string): boolean => LOCKED.some((p) => path.startsWith(p));

export interface LockRow {
  path: string;
  old: string | null;
  new: string | null;
  reason: string;
}

export interface SpecLock {
  /** Tests tagged `@web`; may only shrink. */
  webOnly: number;
  files: Record<string, string>;
  rows: LockRow[];
}

/** Rows of `lock` that `head` does not have. */
export function newRows(lock: SpecLock, head: SpecLock | null): LockRow[] {
  return lock.rows.slice(head?.rows.length ?? 0);
}

export interface LockState {
  lock: SpecLock | null;
  head: SpecLock | null;
  /** Blob ids of the locked files in the working tree. */
  current: Record<string, string>;
  webOnly: number;
  staged: readonly string[];
}

export function lockViolations({ lock, head, current, webOnly, staged }: LockState): string[] {
  if (!lock) return head ? [`${LOCK_PATH} is gone`] : [];
  const out: string[] = [];
  for (const path of new Set([...Object.keys(lock.files), ...Object.keys(current)])) {
    if (lock.files[path] !== current[path]) {
      out.push(`${path} changed without a lock row (specLock.ts --row <reason>)`);
    }
  }
  if (webOnly > lock.webOnly)
    out.push(`@web tests rose to ${webOnly}, lock allows ${lock.webOnly}`);
  if (!head) return out;

  if (JSON.stringify(lock.rows.slice(0, head.rows.length)) !== JSON.stringify(head.rows)) {
    out.push('lock rows are append-only');
  }
  if (lock.webOnly > head.webOnly) out.push('the @web count of the lock may only shrink');
  const added = newRows(lock, head);
  for (const path of new Set([...Object.keys(head.files), ...Object.keys(lock.files)])) {
    const [was, is] = [head.files[path] ?? null, lock.files[path] ?? null];
    if (was === is) continue;
    const row = added.some(
      (r) => r.path === path && r.old === was && r.new === is && r.reason.trim() !== '',
    );
    if (!row) out.push(`${path} moved in the lock without a row giving old id, new id and reason`);
  }
  if (added.length > 0 && staged.includes(LOCK_PATH)) {
    for (const path of staged) {
      if (path === LOCK_PATH || path === PENDING_PATH || isLocked(path)) continue;
      out.push(`${path} is staged with a lock row; commit harness changes alone`);
    }
  }
  return out;
}

export function readHead<T>(path: string): T | null {
  if (!gitOk(['cat-file', '-e', `HEAD:${path}`])) return null;
  return JSON.parse(git(['show', `HEAD:${path}`])) as T;
}

export const readWorking = <T>(path: string): T | null =>
  existsSync(join(ROOT, path)) ? readJson<T>(join(ROOT, path)) : null;

function currentFiles(): Record<string, string> {
  const listed = git(['ls-files', '-z', '--cached', '--others', '--exclude-standard'])
    .split('\0')
    .filter((f) => f && isLocked(f) && existsSync(join(ROOT, f)));
  const files = [...new Set(listed)].sort();
  if (files.length === 0) return {};
  const ids = git(['hash-object', '--', ...files])
    .trim()
    .split('\n');
  return Object.fromEntries(files.map((f, i) => [f, ids[i] as string]));
}

export function countWebOnly(sources: Iterable<string>): number {
  let n = 0;
  for (const source of sources) n += source.match(/@web(?![\w/-])/g)?.length ?? 0;
  return n;
}

function webOnlyNow(files: Record<string, string>): number {
  const specs = Object.keys(files).filter((f) => f.endsWith('.spec.ts'));
  return countWebOnly(specs.map((f) => readFileSync(join(ROOT, f), 'utf8')));
}

export function specLockHits(): string[] {
  const lock = readWorking<SpecLock>(LOCK_PATH);
  const head = readHead<SpecLock>(LOCK_PATH);
  if (!lock && !head) return [];
  const current = currentFiles();
  return lockViolations({
    lock,
    head,
    current,
    webOnly: webOnlyNow(current),
    staged: git(['diff', '--cached', '--name-only']).split('\n').filter(Boolean),
  });
}

function main(argv: string[]): number {
  const lock = readWorking<SpecLock>(LOCK_PATH);
  if (argv[0] === '--write') {
    if (lock) {
      console.error(`specLock: ${LOCK_PATH} exists; add rows with --row <reason>`);
      return 1;
    }
    const files = currentFiles();
    writeJson(join(ROOT, LOCK_PATH), { webOnly: webOnlyNow(files), files, rows: [] });
    console.log(`specLock: ${Object.keys(files).length} files locked`);
    return 0;
  }
  if (argv[0] === '--row') {
    const reason = argv[1]?.trim();
    if (!lock || !reason) {
      console.error('specLock: --row <reason> needs a lock and a reason');
      return 1;
    }
    const files = currentFiles();
    const rows: LockRow[] = [];
    for (const path of new Set([...Object.keys(lock.files), ...Object.keys(files)])) {
      const [was, is] = [lock.files[path] ?? null, files[path] ?? null];
      if (was !== is) rows.push({ path, old: was, new: is, reason });
    }
    const webOnly = Math.min(lock.webOnly, webOnlyNow(files));
    writeJson(join(ROOT, LOCK_PATH), { webOnly, files, rows: [...lock.rows, ...rows] });
    console.log(`specLock: ${rows.length} rows added`);
    return 0;
  }
  const hits = specLockHits();
  for (const hit of hits) console.error(`specLock: ${hit}`);
  return hits.length > 0 ? 1 : 0;
}

if (import.meta.main) process.exit(main(process.argv.slice(2)));
