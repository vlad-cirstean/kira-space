/**
 * Input stamps shared by `lint-all.ts` and `lint-rules.ts`: a member whose inputs hash to the stamp
 * of its last green run would only repeat that run, so it is skipped.
 *
 * The digest covers the member's command, each input file's working-tree blob id and its index
 * blob id (a staged edit counts even when the working tree differs), and on request the installed
 * packages, the Go version and HEAD. Stamps live under node_modules/.cache, are written after a
 * green run only, and are ignored under `CI`, `KIRA_LINT_FULL=1` or `--full`.
 */
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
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
  /** Compares with git history: HEAD and the base branch join the stamp. */
  head?: boolean;
}

/** Files every member depends on through its own runner. */
export const RUNNER_FILES = ['package.json', 'scripts/lintStamp.ts'];

export interface Inputs {
  all: string[];
  work: Map<string, string>;
  index: Map<string, string>;
  go: string;
  head: string;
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

export async function readInputs(): Promise<Inputs> {
  const all = files();
  const work = new Map((await blobIds(all)).map((id, i) => [all[i] as string, id]));
  const index = new Map<string, string>();
  for (const line of git(['ls-files', '-s', '-z']).split('\0')) {
    const m = /^\d+ ([0-9a-f]+) \d\t(.*)$/.exec(line);
    if (m) index.set(m[2] as string, m[1] as string);
  }
  const go = (await runCmd(['go', 'env', 'GOVERSION'], ROOT).catch(() => 'none')).trim();
  const head = git(['rev-parse', 'HEAD']).trim();
  return { all, work, index, go, head };
}

/** What the member reads, as one digest. `own` are the runner's files: always inputs. */
export function inputsDigest(m: Member, inp: Inputs, own: readonly string[]): string {
  const h = createHash('sha256');
  h.update(`${m.cmd}\0`);
  const ownSet = new Set([...RUNNER_FILES, ...own]);
  for (const f of inp.all) {
    if (m.reads ? !m.reads.test(f) && !ownSet.has(f) : m.skips?.test(f) && !ownSet.has(f)) continue;
    h.update(`${f}\0${inp.work.get(f)}\0${inp.index.get(f) ?? '-'}\n`);
  }
  // A path deleted from the working tree but still indexed is an input too.
  for (const [f, id] of inp.index) {
    if (inp.work.has(f)) continue;
    if (m.reads ? !m.reads.test(f) && !ownSet.has(f) : m.skips?.test(f) && !ownSet.has(f)) continue;
    h.update(`${f}\0gone\0${id}\n`);
  }
  if (m.installed) {
    const dir = join(ROOT, 'node_modules/.bun');
    h.update(`installed ${existsSync(dir) ? statSync(dir).mtimeMs : 'none'}\n`);
  }
  if (m.go) h.update(`go ${inp.go}\n`);
  if (m.head) h.update(`head ${inp.head} ${process.env.GITHUB_BASE_REF ?? ''}\n`);
  return h.digest('hex');
}

export const stampDir = (set: string): string => join(ROOT, 'node_modules/.cache', set);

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
  const [out, err, code] = await Promise.all([
    new Response(proc.stdout).text(),
    new Response(proc.stderr).text(),
    proc.exited,
  ]);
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
      if (r.status === 'pass' && !set.full) writeStamp(dir, m, digests.get(m.name) as string);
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
