#!/usr/bin/env bun
/**
 * `bun run lint:all`: every lint member, concurrently, output printed per member when it ends.
 *
 * bun scripts/lint-all.ts [--full] [member...]
 *
 * A member whose inputs hash to its stored stamp is skipped: it would only repeat its last green
 * run. Stamps live under node_modules/.cache, are written after a green run only, and are ignored
 * with `--full`, `KIRA_LINT_FULL=1` or `CI`. Heavy batches, the chapter close and the pre-push of
 * a chapter use `bun run lint:all:full`. `KIRA_LINT_JOBS` sets how many members run at once.
 */
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { git, ROOT, runCmd } from './dedup/config';

interface Member {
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
}

const NO_GO_INPUT = /^(docs|site|apps\/kira-space-gpui)\//;
const NO_NATIVE = /\.(go|rs)$|(^|\/)(go\.(mod|sum)|Cargo\.(toml|lock))$/;

// Start order, slowest first, so the job cap leaves the long members the most overlap.
const MEMBERS: Member[] = [
  { name: 'rules', cmd: 'bun run lint:rules', installed: true, go: true },
  {
    name: 'dead-go',
    cmd: 'bun run lint:dead:go',
    skips: NO_GO_INPUT,
    go: true,
  },
  {
    name: 'licenses',
    cmd: 'bun run lint:licenses',
    reads:
      /(^|\/)(package\.json|bun\.lock|go\.(mod|sum)|Cargo\.(toml|lock))$|^scripts\/(dedup\/config|checks\/(licenses|licensePolicy|gotool|cargo|ratchet|baselines\/licenses))/,
    installed: true,
    go: true,
  },
  { name: 'cycles', cmd: 'bun run lint:cycles', skips: NO_NATIVE, installed: true },
  {
    name: 'go',
    cmd: 'bun run lint:go',
    skips: NO_GO_INPUT,
    go: true,
  },
  { name: 'dead', cmd: 'bun run lint:dead', skips: NO_NATIVE, installed: true },
  { name: 'biome', cmd: 'node_modules/.bin/biome check .', skips: NO_NATIVE, installed: true },
];

const STAMP_DIR = join(ROOT, 'node_modules/.cache/lint-all');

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

/** What the member reads, as one digest: its command, this script, each input file's blob id. */
async function inputsDigest(
  m: Member,
  all: string[],
  ids: Map<string, string>,
  go: string,
): Promise<string> {
  const h = createHash('sha256');
  h.update(`${m.cmd}\0`);
  const own = new Set(['scripts/lint-all.ts', 'package.json']);
  for (const f of all) {
    if (m.reads ? !m.reads.test(f) && !own.has(f) : m.skips?.test(f) && !own.has(f)) continue;
    h.update(`${f}\0${ids.get(f)}\n`);
  }
  if (m.installed) {
    const dir = join(ROOT, 'node_modules/.bun');
    h.update(`installed ${existsSync(dir) ? statSync(dir).mtimeMs : 'none'}\n`);
  }
  if (m.go) h.update(`go ${go}\n`);
  return h.digest('hex');
}

interface Outcome {
  member: Member;
  status: 'pass' | 'fail' | 'skipped';
  seconds: number;
  output: string;
  note: string;
}

async function runMember(m: Member): Promise<{ ok: boolean; output: string; seconds: number }> {
  const started = Date.now();
  const proc = Bun.spawn(['sh', '-c', m.cmd], {
    cwd: ROOT,
    stdout: 'pipe',
    stderr: 'pipe',
    env: { ...process.env, FORCE_COLOR: '0' },
  });
  const [out, err, code] = await Promise.all([
    new Response(proc.stdout).text(),
    new Response(proc.stderr).text(),
    proc.exited,
  ]);
  return { ok: code === 0, output: out + err, seconds: (Date.now() - started) / 1000 };
}

async function main(argv: string[]): Promise<number> {
  const full = argv.includes('--full') || process.env.KIRA_LINT_FULL === '1' || !!process.env.CI;
  const asked = argv.filter((a) => !a.startsWith('--'));
  const members = asked.length ? MEMBERS.filter((m) => asked.includes(m.name)) : MEMBERS;
  const jobs = Math.max(1, Number(process.env.KIRA_LINT_JOBS) || 3);

  let stamps = new Map<string, string>();
  if (!full) {
    const all = files();
    const ids = new Map((await blobIds(all)).map((id, i) => [all[i] as string, id]));
    const go = (await runCmd(['go', 'env', 'GOVERSION'], ROOT).catch(() => 'none')).trim();
    stamps = new Map(
      await Promise.all(
        members.map(async (m) => [m.name, await inputsDigest(m, all, ids, go)] as [string, string]),
      ),
    );
  }

  const outcomes: Outcome[] = [];
  const queue: Member[] = [];
  for (const m of members) {
    const stamp = join(STAMP_DIR, m.name);
    if (!full && existsSync(stamp) && readFileSync(stamp, 'utf8') === stamps.get(m.name)) {
      outcomes.push({
        member: m,
        status: 'skipped',
        seconds: 0,
        output: '',
        note: 'inputs unchanged since its last green run',
      });
    } else queue.push(m);
  }
  for (const o of outcomes) console.log(`lint:all: ${o.member.name} skipped, ${o.note}`);

  const worker = async (): Promise<void> => {
    for (let m = queue.shift(); m; m = queue.shift()) {
      const r = await runMember(m);
      console.log(
        `\n=== ${m.name} (${m.cmd}): ${r.ok ? 'pass' : 'FAIL'} in ${r.seconds.toFixed(1)}s`,
      );
      if (r.output.trim()) console.log(r.output.trimEnd());
      if (r.ok && !full && !process.env.CI) {
        mkdirSync(STAMP_DIR, { recursive: true });
        writeFileSync(join(STAMP_DIR, m.name), stamps.get(m.name) as string);
      }
      outcomes.push({
        member: m,
        status: r.ok ? 'pass' : 'fail',
        seconds: r.seconds,
        output: r.output,
        note: '',
      });
    }
  };
  const started = Date.now();
  await Promise.all(Array.from({ length: Math.min(jobs, queue.length) }, worker));

  console.log('\nlint:all summary');
  for (const o of MEMBERS.map((m) => outcomes.find((x) => x.member === m)).filter((x) => x)) {
    const x = o as Outcome;
    const time = x.status === 'skipped' ? 'skipped' : `${x.seconds.toFixed(1)}s`;
    console.log(`  ${x.status.padEnd(7)} ${x.member.name.padEnd(9)} ${time}`);
  }
  const failed = outcomes.filter((o) => o.status === 'fail');
  console.log(
    `lint:all: ${failed.length ? `${failed.length} failed` : 'green'}, ${((Date.now() - started) / 1000).toFixed(1)}s wall`,
  );
  return failed.length ? 1 : 0;
}

if (import.meta.main) process.exit(await main(process.argv.slice(2)));
