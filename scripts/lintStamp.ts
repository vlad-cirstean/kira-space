/**
 * Input stamps shared by `lint-all.ts` and `lint-rules.ts`: a member whose inputs hash to the stamp
 * of its last green run would only repeat that run, so it is skipped.
 *
 * The digest covers the member's command, each input file's working-tree blob id and its index
 * blob id (a staged edit counts even when the working tree differs), and on request the install,
 * the Go version and the history a check compares with. Stamps are content keys, so they live in
 * the git common dir, shared by every worktree. A stamp is written after a green run only, and
 * only when the inputs are unchanged by the run; `CI`, `KIRA_LINT_FULL=1` and `--full` ignore them.
 */
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { LOCK_PATH, PENDING_PATH } from './checks/specLock';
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
  /** Compares with git history (spec lock and pending list): those files at HEAD and at the base
   * branch, and the staged names, join the stamp. */
  history?: boolean;
}

/** Files every member depends on through its own runner. */
export const RUNNER_FILES = ['package.json', 'scripts/lintStamp.ts'];

export interface Inputs {
  all: string[];
  work: Map<string, string>;
  index: Map<string, string>;
  go: string;
  history: string;
  install: string;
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
  const out = await runCmd(['git', 'hash-object', '--stdin-paths'], ROOT, {
    input: `${paths.join('\n')}\n`,
  });
  return out.trim().split('\n');
}

const HISTORY_FILES = [LOCK_PATH, PENDING_PATH];

/** What the history rules read: the lock files at HEAD and at the base, and the staged names. */
function historyState(): string {
  const base = process.env.GITHUB_BASE_REF;
  const refs = ['HEAD'];
  if (base) refs.push(git(['merge-base', `origin/${base}`, 'HEAD']).trim());
  const ids = refs.flatMap((r) =>
    HISTORY_FILES.map((f) => {
      try {
        return git(['rev-parse', `${r}:${f}`]).trim();
      } catch {
        return 'none';
      }
    }),
  );
  const staged = git(['diff', '--cached', '--name-only', '-z']);
  return `${ids.join(' ')} ${base ?? ''} ${createHash('sha256').update(staged).digest('hex')}`;
}

/** The lockfile fixes the install; the Bun version is the only other input. */
function installState(work: Map<string, string>): string {
  return `${work.get('bun.lock') ?? 'none'} ${Bun.version}`;
}

export async function readInputs(): Promise<Inputs> {
  const all = files();
  const work = new Map((await blobIds(all)).map((id, i) => [all[i] as string, id]));
  const index = new Map<string, string>();
  for (const line of git(['ls-files', '-s', '-z']).split('\0')) {
    const m = /^\d+ ([0-9a-f]+) \d\t(.*)$/.exec(line);
    if (m) index.set(m[2] as string, m[1] as string);
  }
  const go = (await runCmd(['go', 'env', 'GOVERSION'], ROOT).catch(() => 'none')).trim();
  return { all, work, index, go, history: historyState(), install: installState(work) };
}

/** What the member reads, as one digest. `own` are the runner's files: always inputs. */
export function inputsDigest(m: Member, inp: Inputs, own: readonly string[]): string {
  const h = createHash('sha256');
  h.update(`${m.cmd}\0`);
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
  if (m.history) h.update(`history ${inp.history}\n`);
  return h.digest('hex');
}

export const stampDir = (set: string): string =>
  join(resolve(ROOT, git(['rev-parse', '--git-common-dir']).trim()), 'kira-lint-stamps', set);

export function isFresh(dir: string, m: Member, digest: string): boolean {
  const stamp = join(dir, m.name);
  return existsSync(stamp) && readFileSync(stamp, 'utf8') === digest;
}

export function writeStamp(dir: string, m: Member, digest: string): void {
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, m.name), digest);
}

export interface Outcome {
  member: Member;
  status: 'pass' | 'fail' | 'skipped';
  seconds: number;
  output: string;
}

async function runMember(m: Member, full: boolean): Promise<Outcome> {
  const started = Date.now();
  const proc = Bun.spawn(['sh', '-c', m.cmd], {
    cwd: ROOT,
    stdout: 'pipe',
    stderr: 'pipe',
    // A nested stamped runner must not skip under a full run.
    env: { ...process.env, FORCE_COLOR: '0', ...(full ? { KIRA_LINT_FULL: '1' } : {}) },
  });
  const text = (stream: ReadableStream): Promise<string> => new Response(stream).text();
  const [out, err, code] = await Promise.all([text(proc.stdout), text(proc.stderr), proc.exited]);
  return {
    member: m,
    status: code === 0 ? 'pass' : 'fail',
    seconds: (Date.now() - started) / 1000,
    output: out + err,
  };
}

export interface RunSet {
  label: string;
  /** Every member, in start order: the summary lists them so. */
  members: Member[];
  /** Subset to run; defaults to all. */
  asked?: string[];
  stamps: string;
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
  const dir = stampDir(set.stamps);
  const digests = new Map<string, string>();
  if (!set.full) {
    const inputs = await readInputs();
    for (const m of members) digests.set(m.name, inputsDigest(m, inputs, set.own));
  }
  const outcomes: Outcome[] = [];
  const queue: Member[] = [];
  for (const m of members) {
    if (!set.full && isFresh(dir, m, digests.get(m.name) as string)) {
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
      // An edit made while the member ran was not checked: stamp only unchanged inputs.
      if (r.status === 'pass' && !set.full) {
        const again = inputsDigest(m, await readInputs(), set.own);
        if (again === digests.get(m.name)) writeStamp(dir, m, again);
        else console.log(`${set.label}: ${m.name} inputs changed during the run, no stamp`);
      }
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
