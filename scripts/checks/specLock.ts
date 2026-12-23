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
import { dotted, type Node, parseTs, walk } from './astWalk';
import { DESCRIBE_CALL, isWebTagged, TEST_CALL } from './specNeutral';

export const LOCK_PATH = 'scripts/checks/baselines/spec-lock.json';
export const PENDING_PATH = 'scripts/checks/baselines/gpui-pending.json';

const LOCKED = [
  'apps/kira-space/tests/ui/',
  'apps/kira-space/tests/contract/',
  'apps/kira-space/tests/support/',
  'apps/kira-space/playwright.gpui.config.ts',
  'packages/workbench/src/testing/ui/',
  'apps/kira-space-gpui/crates/kira-testhost/',
  'apps/kira-space-gpui/crates/kira-ui/src/mark',
  'apps/kira-space-gpui/crates/kira-backend/src/fake.rs',
  'scripts/checks/specLock.ts',
  'scripts/checks/gpuiPending.ts',
  'scripts/checks/specNeutral.ts',
  'scripts/checks/webTag.ts',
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
  /** Ids at the first lock, where each path's chain of rows starts. */
  initial: Record<string, string>;
  files: Record<string, string>;
  rows: LockRow[];
}

/** Rows of `lock` that `head` does not have. */
export function newRows(lock: SpecLock, head: SpecLock | null): LockRow[] {
  return lock.rows.slice(head?.rows.length ?? 0);
}

/** The rows alone tell how each path got from its first id to the one the lock holds, so the
 * check needs no earlier commit. */
function chainViolations(lock: SpecLock): string[] {
  const at = new Map<string, string | null>(Object.entries(lock.initial));
  const out: string[] = [];
  for (const row of lock.rows) {
    if (row.reason.trim() === '') out.push(`${row.path} has a lock row without a reason`);
    if ((at.get(row.path) ?? null) !== row.old) {
      out.push(`${row.path} has a lock row whose old id is not the id before it`);
    }
    at.set(row.path, row.new);
  }
  for (const path of new Set([...at.keys(), ...Object.keys(lock.files)])) {
    if ((at.get(path) ?? null) !== (lock.files[path] ?? null)) {
      out.push(`${path} moved in the lock without a row giving old id, new id and reason`);
    }
  }
  return out;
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
  out.push(...chainViolations(lock));
  if (!head) return out;

  if (JSON.stringify(lock.initial) !== JSON.stringify(head.initial)) {
    out.push('the first ids of the lock never change');
  }
  if (JSON.stringify(lock.rows.slice(0, head.rows.length)) !== JSON.stringify(head.rows)) {
    out.push('lock rows are append-only');
  }
  if (lock.webOnly > head.webOnly) out.push('the @web count of the lock may only shrink');
  const added = newRows(lock, head);
  if (added.length > 0 && staged.includes(LOCK_PATH)) {
    for (const path of staged) {
      if (path === LOCK_PATH || path === PENDING_PATH || isLocked(path)) continue;
      out.push(`${path} is staged with a lock row; commit harness changes alone`);
    }
  }
  return out;
}

export function readAt<T>(ref: string, path: string): T | null {
  if (!gitOk(['cat-file', '-e', `${ref}:${path}`])) return null;
  return JSON.parse(git(['show', `${ref}:${path}`])) as T;
}

/**
 * The commit the history rules compare with: `KIRA_CHECK_BASE` (push and join pass the remote tip
 * or the chapter tip, as `HEAD` is the change itself there), the merge base with the target in CI,
 * else `HEAD` (a commit). `undefined` when that base cannot be read.
 */
export function checkBase(): string | undefined {
  const given = process.env.KIRA_CHECK_BASE;
  if (given) return gitOk(['rev-parse', '--verify', `${given}^{commit}`]) ? given : undefined;
  const target = process.env.GITHUB_BASE_REF;
  if (!target) return 'HEAD';
  if (!gitOk(['merge-base', `origin/${target}`, 'HEAD'])) return undefined;
  return git(['merge-base', `origin/${target}`, 'HEAD']).trim();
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

/** Tests a browser alone runs: each `test` call that is tagged or sits in a tagged `describe`. */
export function countWebOnly(sources: Iterable<string>): number {
  let n = 0;
  const isCall = (node: Node, name: RegExp): boolean =>
    node.type === 'CallExpression' && name.test(dotted(node.callee));
  for (const source of sources) {
    walk(parseTs(source), (node, ancestors) => {
      const body = node.arguments?.at(-1) as Node | undefined;
      if (!isCall(node, TEST_CALL) || !/Function/.test(body?.type ?? '')) return;
      const tagged = [node, ...ancestors.filter((a) => isCall(a, DESCRIBE_CALL))];
      if (tagged.some(isWebTagged)) n++;
    });
  }
  return n;
}

function webOnlyNow(files: Record<string, string>): number {
  const specs = Object.keys(files).filter((f) => f.endsWith('.spec.ts'));
  return countWebOnly(specs.map((f) => readFileSync(join(ROOT, f), 'utf8')));
}

export function specLockHits(): string[] {
  const lock = readWorking<SpecLock>(LOCK_PATH);
  const base = checkBase();
  if (!base) return ['no base to compare the lock with: check out with full history'];
  const head = readAt<SpecLock>(base, LOCK_PATH);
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
    const first = { webOnly: webOnlyNow(files), initial: files, files, rows: [] };
    writeJson(join(ROOT, LOCK_PATH), first);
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
    const next = { ...lock, webOnly, files, rows: [...lock.rows, ...rows] };
    writeJson(join(ROOT, LOCK_PATH), next);
    console.log(`specLock: ${rows.length} rows added`);
    return 0;
  }
  const hits = specLockHits();
  for (const hit of hits) console.error(`specLock: ${hit}`);
  return hits.length > 0 ? 1 : 0;
}

if (import.meta.main) process.exit(main(process.argv.slice(2)));
