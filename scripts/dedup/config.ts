/** Shared paths, thresholds and helpers for the duplication ratchet (`scripts/dedup/`). */
import { spawn, spawnSync } from 'node:child_process';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';

export const ROOT = join(import.meta.dir, '..', '..');
export const TOOL_DIR = join(ROOT, 'scripts', 'dedup');

/** Metric inputs of the ratchet. */
export const JSCPD_MIN_TOKENS = 50;
export const JSCPD_MIN_LINES = 5;
export const DUPL_THRESHOLD = 100;

export function readJson<T>(path: string): T {
  return JSON.parse(readFileSync(path, 'utf8')) as T;
}

/** Biome-style layout: two-space indent and a trailing newline. */
export function writeJson(path: string, value: unknown): void {
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, `${JSON.stringify(value, null, 2)}\n`);
}

export function git(args: string[], cwd: string = ROOT): string {
  const r = spawnSync('git', args, { cwd, encoding: 'utf8', maxBuffer: 1 << 28 });
  if (r.status !== 0) throw new Error(`git ${args.join(' ')}: ${r.stderr.trim()}`);
  return r.stdout;
}

export function gitOk(args: string[], cwd: string = ROOT): boolean {
  return spawnSync('git', args, { cwd, stdio: 'ignore' }).status === 0;
}

/** Runs a command; resolves stdout. `okCodes` lists exit codes that still count as success. */
export function runCmd(
  cmd: readonly string[],
  cwd: string,
  opts: { input?: string; okCodes?: readonly number[]; env?: NodeJS.ProcessEnv } = {},
): Promise<string> {
  return new Promise((resolve, reject) => {
    const child = spawn(cmd[0], cmd.slice(1), {
      cwd,
      env: opts.env,
      stdio: ['pipe', 'pipe', 'pipe'],
    });
    const out: Buffer[] = [];
    let err = '';
    child.stdout.on('data', (d: Buffer) => out.push(d));
    child.stderr.on('data', (d) => {
      err += d;
    });
    child.on('error', reject);
    child.on('close', (code) =>
      code === 0 || (code !== null && opts.okCodes?.includes(code))
        ? resolve(Buffer.concat(out).toString('utf8'))
        : reject(new Error(`${cmd.join(' ')} exited ${code}: ${err.trim()}`)),
    );
    child.stdin.end(opts.input ?? '');
  });
}
