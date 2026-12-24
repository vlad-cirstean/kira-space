/**
 * Input stamps shared by `lint-all.ts`, `lint-rules.ts` and `stamped.ts`: a member whose inputs
 * hash to a green receipt would only repeat that run, so it is skipped.
 *
 * The digest covers the member's command, runner files, each input file's working-tree blob id and
 * index blob id (a staged edit counts even when the working tree differs), the OS and Bun version,
 * and on request the install, git-ignored input directories hashed by content, the Go and Rust
 * toolchains and the history a check compares with. A receipt is one file per digest under
 * `<git common dir>/kira-stamps/<member>/`, shared by every worktree (`KIRA_STAMP_DIR` moves it),
 * written after a green run only and only when the inputs are unchanged by the run. A red run
 * leaves its output in `<digest>.log`. `CI`, `KIRA_LINT_FULL=1` and `--full` ignore stamps.
 */
import { createHash } from 'node:crypto';
import {
  existsSync,
  mkdirSync,
  readdirSync,
  renameSync,
  statSync,
  unlinkSync,
  writeFileSync,
} from 'node:fs';
import { join, resolve } from 'node:path';
import { checkBase, LEGACY_LOCK_PATH, LOCK_PATH, PENDING_PATH } from './checks/specLock';
import { git, ROOT, runCmd } from './dedup/config';

export interface Member {
  name: string;
  cmd: string;
  /** Tracked and untracked-unignored files that can change the verdict; `undefined` is all. */
  reads?: RegExp;
  /** Tracked or untracked files the member never reads. */
  skips?: RegExp;
  /** Reads the installed packages, which no tracked file shows. */
  installed?: boolean;
  /** Go toolchain version joins the stamp. */
  go?: boolean;
  /** Rust toolchain version joins the stamp. */
  rust?: boolean;
  /** Git-ignored directories the member reads, hashed by content (generated bindings, bundles). */
  ignored?: string[];
  /** Compares with git history (spec lock and pending list): those files at the check base and
   * the staged names join the stamp. */
  history?: boolean;
}

/** Files every member depends on through its own runner. */
export const RUNNER_FILES = ['package.json', 'scripts/lintStamp.ts'];

/** Git-ignored directories that feed typecheck and the Go sidecar tests. */
export const GENERATED = ['apps/kira-space/frontend/bindings'];
export const BUNDLES = ['apps/kira-space/frontend/dist', 'apps/kira-space/frontend/dist-mobile'];

const KEEP_DAYS = 14;

export interface Inputs {
  all: string[];
  work: Map<string, string>;
  index: Map<string, string>;
  go: string;
  rust: string;
  history: string;
  install: string;
  ignored: Map<string, string>;
}

export function isFull(argv: string[]): boolean {
  return argv.includes('--full') || process.env.KIRA_LINT_FULL === '1' || !!process.env.CI;
}

function files(): string[] {
  return [
    ...new Set(
      git(['ls-files', '-z', '--cached', '--others', '--exclude-standard'])
        .split('\0')
        .filter((f) => f && existsSync(join(ROOT, f))),
    ),
  ].sort();
}

async function blobIds(paths: string[]): Promise<string[]> {
  if (paths.length === 0) return [];
  const out = await runCmd(['git', 'hash-object', '--stdin-paths'], ROOT, {
    input: `${paths.join('\n')}\n`,
  });
  return out.trim().split('\n');
}

const HISTORY_FILES = [LOCK_PATH, LEGACY_LOCK_PATH, PENDING_PATH];

/** What the history rules read: the lock files at the check base and the staged names. */
function historyState(): string {
  const base = checkBase();
  const ids = HISTORY_FILES.map((f) => {
    try {
      return git(['rev-parse', `${base}:${f}`]).trim();
    } catch {
      return 'none';
    }
  });
  const staged = git(['diff', '--cached', '--name-only', '-z']);
  return `${base ? ids.join(' ') : 'nobase'} ${createHash('sha256').update(staged).digest('hex')}`;
}

/** The lockfile and the sorted entry names of the install: stable across worktrees. */
function installState(work: Map<string, string>): string {
  const dir = join(ROOT, 'node_modules/.bun');
  const names = existsSync(dir) ? readdirSync(dir).sort().join('\n') : 'none';
  return `${work.get('bun.lock') ?? 'none'} ${createHash('sha256').update(names).digest('hex')}`;
}

function filesUnder(dir: string): string[] {
  const base = join(ROOT, dir);
  if (!existsSync(base)) return [];
  return readdirSync(base, { recursive: true, encoding: 'utf8' })
    .map((rel) => `${dir}/${rel}`)
    .filter((p) => statSync(join(ROOT, p)).isFile())
    .sort();
}

/** Content hash of a git-ignored directory, which no `git ls-files` lists. */
async function ignoredState(dirs: string[]): Promise<Map<string, string>> {
  const out = new Map<string, string>();
  for (const dir of dirs) {
    const paths = filesUnder(dir);
    const ids = await blobIds(paths);
    out.set(
      dir,
      createHash('sha256')
        .update(paths.map((p, i) => `${p}\0${ids[i]}`).join('\n'))
        .digest('hex'),
    );
  }
  return out;
}

const version = (cmd: string[]): Promise<string> =>
  runCmd(cmd, ROOT)
    .then((v) => v.trim())
    .catch(() => 'none');

export async function readInputs(members: readonly Member[]): Promise<Inputs> {
  const all = files();
  const work = new Map((await blobIds(all)).map((id, i) => [all[i] as string, id]));
  const index = new Map<string, string>();
  for (const line of git(['ls-files', '-s', '-z']).split('\0')) {
    const m = /^\d+ ([0-9a-f]+) \d\t(.*)$/.exec(line);
    if (m) index.set(m[2] as string, m[1] as string);
  }
  return {
    all,
    work,
    index,
    go: members.some((m) => m.go) ? await version(['go', 'env', 'GOVERSION']) : '',
    rust: members.some((m) => m.rust) ? await version(['rustc', '-V']) : '',
    history: historyState(),
    install: installState(work),
    ignored: await ignoredState([...new Set(members.flatMap((m) => m.ignored ?? []))]),
  };
}

/** What the member reads, as one digest. `own` are the runner's files: always inputs. */
export function inputsDigest(m: Member, inp: Inputs, own: readonly string[]): string {
  const h = createHash('sha256');
  h.update(`${m.cmd}\0${process.platform} ${process.arch} bun ${Bun.version}\0`);
  const ownSet = new Set([...RUNNER_FILES, ...own]);
  const reads = (f: string): boolean =>
    ownSet.has(f) || (m.reads ? m.reads.test(f) : !m.skips?.test(f));
  for (const f of inp.all) {
    if (reads(f)) h.update(`${f}\0${inp.work.get(f)}\0${inp.index.get(f) ?? '-'}\n`);
  }
  // A path deleted from the working tree but still indexed is an input too.
  for (const [f, id] of inp.index) {
    if (!inp.work.has(f) && reads(f)) h.update(`${f}\0gone\0${id}\n`);
  }
  if (m.installed) h.update(`installed ${inp.install}\n`);
  if (m.go) h.update(`go ${inp.go}\n`);
  if (m.rust) h.update(`rust ${inp.rust}\n`);
  for (const dir of m.ignored ?? []) h.update(`ignored ${dir} ${inp.ignored.get(dir)}\n`);
  if (m.history) h.update(`history ${inp.history}\n`);
  return h.digest('hex');
}

function stampRoot(): string {
  return (
    process.env.KIRA_STAMP_DIR ??
    join(resolve(ROOT, git(['rev-parse', '--git-common-dir']).trim()), 'kira-stamps')
  );
}

export const isFresh = (m: Member, digest: string): boolean =>
  existsSync(join(stampRoot(), m.name, digest));

function prune(dir: string): void {
  const limit = Date.now() - KEEP_DAYS * 86_400_000;
  for (const f of readdirSync(dir)) {
    const p = join(dir, f);
    if (statSync(p).mtimeMs < limit) unlinkSync(p);
  }
}

/** The receipt an orchestrator reads: when, how long, where, which commit. */
export function writeStamp(m: Member, digest: string, seconds: number): void {
  const dir = join(stampRoot(), m.name);
  mkdirSync(dir, { recursive: true });
  const receipt = JSON.stringify({
    time: new Date().toISOString(),
    seconds,
    worktree: ROOT,
    commit: git(['rev-parse', 'HEAD']).trim(),
    cmd: m.cmd,
  });
  const tmp = join(dir, `.${digest}.${process.pid}`);
  writeFileSync(tmp, `${receipt}\n`);
  renameSync(tmp, join(dir, digest));
  prune(dir);
}

/** A red run keeps its output for the one who fixes it. */
export function writeLog(m: Member, digest: string, output: string): void {
  const dir = join(stampRoot(), m.name);
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, `${digest}.log`), output);
}

export interface Outcome {
  member: Member;
  status: 'pass' | 'fail' | 'skipped';
  seconds: number;
  output: string;
}

/** Runs the member; `stream` prints its output as it comes, else the caller prints it. */
export async function runMember(m: Member, full: boolean, stream = false): Promise<Outcome> {
  const started = Date.now();
  const proc = Bun.spawn(['sh', '-c', m.cmd], {
    cwd: ROOT,
    stdout: 'pipe',
    stderr: 'pipe',
    // A nested stamped runner must not skip under a full run.
    env: { ...process.env, FORCE_COLOR: '0', ...(full ? { KIRA_LINT_FULL: '1' } : {}) },
  });
  const text = async (s: ReadableStream<Uint8Array>, to: NodeJS.WriteStream): Promise<string> => {
    let all = '';
    for await (const chunk of s) {
      const piece = Buffer.from(chunk).toString('utf8');
      all += piece;
      if (stream) to.write(piece);
    }
    return all;
  };
  const [out, err, code] = await Promise.all([
    text(proc.stdout, process.stdout),
    text(proc.stderr, process.stderr),
    proc.exited,
  ]);
  return {
    member: m,
    status: code === 0 ? 'pass' : 'fail',
    seconds: (Date.now() - started) / 1000,
    output: out + err,
  };
}

/**
 * After a run: stamp a green one whose inputs the run left unchanged, log a red one. An edit made
 * while the member ran was not checked, so it gets no stamp.
 */
export async function settle(
  r: Outcome,
  digest: string,
  members: readonly Member[],
  own: readonly string[],
  label: string,
): Promise<void> {
  const m = r.member;
  if (r.status === 'fail') return writeLog(m, digest, r.output);
  const again = inputsDigest(m, await readInputs(members), own);
  if (again === digest) writeStamp(m, digest, r.seconds);
  else console.log(`${label}: ${m.name} inputs changed during the run, no stamp`);
}

export interface RunSet {
  label: string;
  /** Every member, in start order: the summary lists them so. */
  members: Member[];
  /** Subset to run; defaults to all. */
  asked?: string[];
  /** Files of the calling runner, inputs of every member. */
  own: readonly string[];
  full: boolean;
}

/**
 * Runs the members at most `KIRA_LINT_JOBS` (default 3) at once, skipping each one whose stamp is
 * fresh, printing every member's output when it ends, then a summary. Returns the exit code.
 */
export async function runSet(set: RunSet): Promise<number> {
  const members = set.asked?.length
    ? set.members.filter((m) => set.asked?.includes(m.name))
    : set.members;
  const jobs = Math.max(1, Number(process.env.KIRA_LINT_JOBS) || 3);
  const digests = new Map<string, string>();
  if (!set.full) {
    const inputs = await readInputs(members);
    for (const m of members) digests.set(m.name, inputsDigest(m, inputs, set.own));
  }
  const outcomes: Outcome[] = [];
  const queue: Member[] = [];
  for (const m of members) {
    if (!set.full && isFresh(m, digests.get(m.name) as string)) {
      outcomes.push({ member: m, status: 'skipped', seconds: 0, output: '' });
      console.log(`${set.label}: ${m.name} skipped, inputs unchanged since its last green run`);
    } else queue.push(m);
  }
  const worker = async (): Promise<void> => {
    for (let m = queue.shift(); m; m = queue.shift()) {
      const r = await runMember(m, set.full);
      console.log(
        `\n=== ${m.name} (${m.cmd}): ${r.status === 'pass' ? 'pass' : 'FAIL'} in ${r.seconds.toFixed(1)}s`,
      );
      if (r.output.trim()) console.log(r.output.trimEnd());
      if (!set.full) await settle(r, digests.get(m.name) as string, members, set.own, set.label);
      outcomes.push(r);
    }
  };
  const started = Date.now();
  await Promise.all(Array.from({ length: Math.min(jobs, queue.length) }, worker));

  console.log(`\n${set.label} summary`);
  for (const m of members) {
    const x = outcomes.find((o) => o.member === m) as Outcome;
    const time = x.status === 'skipped' ? 'skipped' : `${x.seconds.toFixed(1)}s`;
    console.log(`  ${x.status.padEnd(7)} ${m.name.padEnd(16)} ${time}`);
  }
  const failed = outcomes.filter((o) => o.status === 'fail');
  console.log(
    `${set.label}: ${failed.length ? `${failed.length} failed` : 'green'}, ${((Date.now() - started) / 1000).toFixed(1)}s wall`,
  );
  return failed.length ? 1 : 0;
}
