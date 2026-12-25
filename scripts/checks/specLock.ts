#!/usr/bin/env bun
/**
 * The UI specs and their harness are locked by git blob id (ids, not a commit: a squash merge drops
 * chapter commits). A change needs a row with a reason, and its commit touches nothing else.
 * Without lock files the check passes.
 *
 * One lock file per stream, so streams never edit the same file. The rows of all files together
 * must lead each path from its first id (in the seed file) to its present id. Present ids are read
 * from the tree, never stored.
 *
 * bun scripts/checks/specLock.ts                             check
 * bun scripts/checks/specLock.ts --write                     first lock
 * bun scripts/checks/specLock.ts --row <stream> <reason>     one row per changed file
 */
import { existsSync, mkdirSync, readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { git, gitOk, ROOT, readJson, writeJson } from '../dedup/config';
import { dotted, type Node, parseTs, walk } from './astWalk';
import { DESCRIBE_CALL, isDesktopTagged, isWebTagged, TEST_CALL } from './specNeutral';

export const LOCK_PATH = 'scripts/checks/baselines/spec-lock';
/** The single-file lock; a base commit from before the split still holds it. */
export const LEGACY_LOCK_PATH = `${LOCK_PATH}.json`;
/** The one stream file that holds the first ids and the `@web` ceiling. */
export const SEED = 'p961';
const STREAM_NAME = /^[a-z0-9][a-z0-9-]*$/;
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

export interface LockFile {
  /** Seed only: most tests that may be tagged `@web`, before any stream's drops. */
  webOnly?: number;
  /** Seed only: ids at the first lock, where each path's rows start. */
  initial?: Record<string, string>;
  /** `@web` tests this stream removed; may only grow. */
  webOnlyDropped?: number;
  /** `@desktop` tests this stream added and removed; each may only grow. */
  desktopAdded?: number;
  desktopDropped?: number;
  rows: LockRow[];
}

/** Lock files by stream name. */
export type SpecLock = Record<string, LockFile>;

const rowsOf = (lock: SpecLock): LockRow[] =>
  Object.keys(lock)
    .sort()
    .flatMap((stream) => lock[stream]!.rows);

/** Rows of `lock` that `head` does not have; each file is append-only. */
export function newRows(lock: SpecLock, head: SpecLock | null): LockRow[] {
  return Object.keys(lock)
    .sort()
    .flatMap((stream) => lock[stream]!.rows.slice(head?.[stream]?.rows.length ?? 0));
}

const webOnlyAllowed = (lock: SpecLock): number =>
  Object.values(lock).reduce((n, f) => n - (f.webOnlyDropped ?? 0), lock[SEED]?.webOnly ?? 0);

const desktopAllowed = (lock: SpecLock): number =>
  Object.values(lock).reduce((n, f) => n + (f.desktopAdded ?? 0) - (f.desktopDropped ?? 0), 0);

const COUNTS = ['webOnlyDropped', 'desktopAdded', 'desktopDropped'] as const;

type Id = string | null;

/**
 * Where the rows leave a path: each row takes one from its old id and gives one to its new id, the
 * first id counting as given. A path whose rows form one chain has a single 1 at its last id. The
 * order of rows, and so of files, does not matter.
 */
function ends(path: string, first: Id, rows: readonly LockRow[]): [Id, number][] {
  const net = new Map<Id, number>([[first, 1]]);
  const add = (id: Id, n: number) => net.set(id, (net.get(id) ?? 0) + n);
  for (const row of rows) {
    if (row.path !== path) continue;
    add(row.old, -1);
    add(row.new, 1);
  }
  return [...net].filter(([, n]) => n !== 0);
}

const lockedPaths = (lock: SpecLock, current: Record<string, string>): Set<string> =>
  new Set([
    ...Object.keys(lock[SEED]?.initial ?? {}),
    ...rowsOf(lock).map((r) => r.path),
    ...Object.keys(current),
  ]);

function chainViolations(lock: SpecLock, current: Record<string, string>): string[] {
  const initial = lock[SEED]?.initial ?? {};
  const rows = rowsOf(lock);
  const out: string[] = [];
  for (const row of rows) {
    if (row.reason.trim() === '') out.push(`${row.path} has a lock row without a reason`);
  }
  for (const path of lockedPaths(lock, current)) {
    const at = ends(path, initial[path] ?? null, rows);
    if (at.length === 1 && at[0]![1] === 1 && at[0]![0] === (current[path] ?? null)) continue;
    out.push(
      `${path} changed without a lock row, or its rows do not form one chain from its first id to ` +
        'its present one (specLock.ts --row <stream> <reason>)',
    );
  }
  return out;
}

function fileViolations(lock: SpecLock): string[] {
  const out: string[] = [];
  if (!lock[SEED]?.initial || lock[SEED].webOnly === undefined) {
    out.push(`${SEED}.json must hold the first ids and the @web count`);
  }
  for (const [stream, file] of Object.entries(lock)) {
    if (stream !== SEED && (file.initial !== undefined || file.webOnly !== undefined)) {
      out.push(`only ${SEED}.json holds first ids or an @web count, not ${stream}.json`);
    }
    for (const key of COUNTS) {
      const count = file[key] ?? 0;
      if (!Number.isInteger(count) || count < 0) {
        out.push(`${stream}.json has a ${key} that is not a count`);
      }
    }
  }
  return out;
}

/** What a stream's file may not do to its version at the base. */
function historyViolations(lock: SpecLock, head: SpecLock): string[] {
  const out: string[] = [];
  const seed = (l: SpecLock) => JSON.stringify([l[SEED]?.initial, l[SEED]?.webOnly]);
  if (seed(lock) !== seed(head)) out.push('the first ids and @web count of the lock never change');
  for (const [stream, was] of Object.entries(head)) {
    const is = lock[stream];
    if (JSON.stringify(is?.rows.slice(0, was.rows.length)) !== JSON.stringify(was.rows)) {
      out.push(`lock rows are append-only (${stream}.json)`);
    }
    for (const key of COUNTS) {
      if ((is?.[key] ?? 0) < (was[key] ?? 0)) {
        out.push(`${key} of the lock never goes down (${stream}.json)`);
      }
    }
  }
  return out;
}

const isLockFile = (path: string): boolean =>
  path.startsWith(`${LOCK_PATH}/`) || path === LEGACY_LOCK_PATH;

export interface LockState {
  lock: SpecLock | null;
  head: SpecLock | null;
  /** Blob ids of the locked files in the working tree. */
  current: Record<string, string>;
  webOnly: number;
  desktopOnly: number;
  /** Tests tagged both ways. */
  bothTags: number;
  staged: readonly string[];
}

export function lockViolations(state: LockState): string[] {
  const { lock, head, current, webOnly, desktopOnly, bothTags, staged } = state;
  if (!lock) return head ? [`${LOCK_PATH} is gone`] : [];
  const out = [...fileViolations(lock), ...chainViolations(lock, current)];
  const allowed = webOnlyAllowed(lock);
  if (webOnly > allowed) out.push(`@web tests rose to ${webOnly}, lock allows ${allowed}`);
  const desktop = desktopAllowed(lock);
  if (desktopOnly > desktop) {
    out.push(`@desktop tests rose to ${desktopOnly}, lock allows ${desktop} (specLock.ts --row)`);
  }
  if (bothTags > 0) out.push(`${bothTags} tests are tagged @web and @desktop: they run nowhere`);
  if (!head) return out;

  out.push(...historyViolations(lock, head));
  if (newRows(lock, head).length > 0 && staged.some(isLockFile)) {
    for (const path of besideRow(staged)) {
      out.push(`${path} is staged with a lock row; commit harness changes alone`);
    }
  }
  return out;
}

/** What a commit that adds lock rows may not touch. */
export const besideRow = (paths: readonly string[]): string[] =>
  paths.filter((p) => !isLockFile(p) && p !== PENDING_PATH && !isLocked(p));

/** Commits authored before this were never held to the rule one by one. An author date, as a
 * rebase keeps it. */
export const PER_COMMIT_SINCE = Date.parse('2026-12-24T18:15:00Z') / 1000;

/** Pushed with harness and code in one commit. Each spec diff was read and no assertion was lost
 * for good; the owner delegated this call on 2026-12-25. */
const PER_COMMIT_EXEMPT = new Set([
  '03346b8f3607b303a98b1a5195f8d7c3e689214e',
  '96f32e6319c5fbbcca4e4fee774dfb50f98a5af8',
  '70f1f5939d57bc0aed0e3a7f68c1bf4b3c2d4681',
  // Gallery twin and crate code in one commit, no spec changed; the owner approved it.
  'e2fc246a9e078e7385c65af393b25a179272e36c',
]);

/** The rule read over each commit since `base`: a CI checkout and a replayed join stage nothing. */
export function commitViolations(base: string): string[] {
  const log = git(['log', '--no-merges', '--format=%H %at', `${base}..HEAD`, '--', LOCK_PATH]);
  const out: string[] = [];
  for (const line of log.split('\n').filter(Boolean)) {
    const [commit, at] = line.split(' ') as [string, string];
    if (Number(at) < PER_COMMIT_SINCE || PER_COMMIT_EXEMPT.has(commit)) continue;
    const was = readLockAt(`${commit}^`);
    const is = readLockAt(commit);
    if (!was || !is || newRows(is, was).length === 0) continue;
    const paths = git(['diff-tree', '--no-commit-id', '--name-only', '-r', '-z', commit]);
    for (const path of besideRow(paths.split('\0').filter(Boolean))) {
      out.push(
        `${path} is in commit ${commit.slice(0, 9)} with a lock row; commit harness changes alone`,
      );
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

const streamOf = (path: string): string => path.slice(LOCK_PATH.length + 1, -'.json'.length);

export function readLock(): SpecLock | null {
  const dir = join(ROOT, LOCK_PATH);
  const names = existsSync(dir) ? readdirSync(dir).filter((n) => n.endsWith('.json')) : [];
  if (names.length === 0) return null;
  return Object.fromEntries(
    names.map((n) => [n.slice(0, -'.json'.length), readJson<LockFile>(join(dir, n))]),
  );
}

export function readLockAt(ref: string): SpecLock | null {
  const paths = git(['ls-tree', '-z', '--name-only', ref, '--', `${LOCK_PATH}/`])
    .split('\0')
    .filter((p) => p.endsWith('.json'));
  if (paths.length > 0) {
    return Object.fromEntries(paths.map((p) => [streamOf(p), readAt<LockFile>(ref, p)!]));
  }
  const old = readAt<LockFile>(ref, LEGACY_LOCK_PATH);
  if (!old) return null;
  const { webOnly, initial, rows } = old;
  return { [SEED]: { webOnly, initial, rows } };
}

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

export interface TagCounts {
  web: number;
  desktop: number;
  both: number;
}

/** Tests one driver alone runs: each `test` call that is tagged or sits in a tagged `describe`. */
export function countTagged(sources: Iterable<string>): TagCounts {
  const counts: TagCounts = { web: 0, desktop: 0, both: 0 };
  const isCall = (node: Node, name: RegExp): boolean =>
    node.type === 'CallExpression' && name.test(dotted(node.callee));
  for (const source of sources) {
    walk(parseTs(source), (node, ancestors) => {
      const body = node.arguments?.at(-1) as Node | undefined;
      if (!isCall(node, TEST_CALL) || !/Function/.test(body?.type ?? '')) return;
      const scopes = [node, ...ancestors.filter((a) => isCall(a, DESCRIBE_CALL))];
      const web = scopes.some(isWebTagged);
      const desktop = scopes.some(isDesktopTagged);
      if (web) counts.web++;
      if (desktop) counts.desktop++;
      if (web && desktop) counts.both++;
    });
  }
  return counts;
}

function taggedNow(files: Record<string, string>): TagCounts {
  const specs = Object.keys(files).filter((f) => f.endsWith('.spec.ts'));
  return countTagged(specs.map((f) => readFileSync(join(ROOT, f), 'utf8')));
}

export function specLockHits(): string[] {
  const lock = readLock();
  const base = checkBase();
  if (!base) return ['no base to compare the lock with: check out with full history'];
  const head = readLockAt(base);
  if (!lock && !head) return [];
  const current = currentFiles();
  const tagged = taggedNow(current);
  const hits = lockViolations({
    lock,
    head,
    current,
    webOnly: tagged.web,
    desktopOnly: tagged.desktop,
    bothTags: tagged.both,
    staged: git(['diff', '--cached', '--name-only']).split('\n').filter(Boolean),
  });
  return [...hits, ...commitViolations(base)];
}

function writeStream(stream: string, file: LockFile): void {
  mkdirSync(join(ROOT, LOCK_PATH), { recursive: true });
  writeJson(join(ROOT, LOCK_PATH, `${stream}.json`), file);
}

function addRows(lock: SpecLock, stream: string, reason: string): number {
  const current = currentFiles();
  const initial = lock[SEED]?.initial ?? {};
  const all = rowsOf(lock);
  const rows: LockRow[] = [];
  for (const path of lockedPaths(lock, current)) {
    const at = ends(path, initial[path] ?? null, all);
    const is = current[path] ?? null;
    if (at.length !== 1 || at[0]![1] !== 1) {
      console.error(
        `specLock: the rows of ${path} fork: two streams changed it from one id. Set the old id ` +
          'of your own unlanded row to the new id of the landed one, then run this again',
      );
      return 1;
    }
    if (at[0]![0] !== is) rows.push({ path, old: at[0]![0], new: is, reason });
  }
  const own = lock[stream] ?? { rows: [] };
  const tagged = taggedNow(current);
  const drop = webOnlyAllowed(lock) - tagged.web;
  const added = tagged.desktop - desktopAllowed(lock);
  const next: LockFile = { ...own, rows: [...own.rows, ...rows] };
  if (drop > 0) next.webOnlyDropped = (own.webOnlyDropped ?? 0) + drop;
  if (added > 0) next.desktopAdded = (own.desktopAdded ?? 0) + added;
  if (added < 0) next.desktopDropped = (own.desktopDropped ?? 0) - added;
  writeStream(stream, next);
  console.log(`specLock: ${rows.length} rows added to ${stream}.json`);
  return 0;
}

function main(argv: string[]): number {
  const lock = readLock();
  if (argv[0] === '--write') {
    if (lock) {
      console.error(`specLock: ${LOCK_PATH} exists; add rows with --row <stream> <reason>`);
      return 1;
    }
    const files = currentFiles();
    const { web, desktop } = taggedNow(files);
    writeStream(SEED, { webOnly: web, desktopAdded: desktop, initial: files, rows: [] });
    console.log(`specLock: ${Object.keys(files).length} files locked`);
    return 0;
  }
  if (argv[0] === '--row') {
    const [, stream, text] = argv;
    const reason = text?.trim();
    if (!lock || !stream || !STREAM_NAME.test(stream) || !reason) {
      console.error('specLock: --row <stream> <reason> needs a lock, a stream name and a reason');
      return 1;
    }
    return addRows(lock, stream, reason);
  }
  const hits = specLockHits();
  for (const hit of hits) console.error(`specLock: ${hit}`);
  return hits.length > 0 ? 1 : 0;
}

if (import.meta.main) process.exit(main(process.argv.slice(2)));
