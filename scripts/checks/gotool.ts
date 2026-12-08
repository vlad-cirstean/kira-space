/** Shared plumbing for checks that drive Go analysis tools (deadcode, govulncheck). */
import { spawn } from 'node:child_process';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { git, ROOT } from '../dedup/config';

/** Every Go module dir (repo-relative, `.` for the root), from git: a new nested module counts. */
export function goModuleDirs(): string[] {
  return git(['ls-files', '*go.mod'])
    .split('\n')
    .filter(Boolean)
    .map((p) => dirname(p))
    .sort();
}

export interface RunOpts {
  cwd: string;
  env?: Record<string, string>;
  /** Exit codes that still count as success. */
  okCodes?: readonly number[];
}

/**
 * Runs a command with the module's own Go toolchain first on PATH. `GOTOOLCHAIN=auto` switches `go`
 * itself, but go/packages-based tools type-check with the PATH `go`, so a stale system Go makes
 * them fail on newer language features.
 */
export async function run(cmd: readonly string[], o: RunOpts): Promise<string> {
  const root = (await spawnOut(['go', 'env', 'GOROOT'], { cwd: o.cwd, env: process.env })).trim();
  const env = { ...process.env, ...o.env, PATH: `${join(root, 'bin')}:${process.env.PATH ?? ''}` };
  return spawnOut(cmd, { cwd: o.cwd, env, okCodes: o.okCodes });
}

function spawnOut(
  cmd: readonly string[],
  o: { cwd: string; env: NodeJS.ProcessEnv; okCodes?: readonly number[] },
): Promise<string> {
  return new Promise((resolve, reject) => {
    const child = spawn(cmd[0], cmd.slice(1), { cwd: o.cwd, env: o.env });
    const out: Buffer[] = [];
    let err = '';
    child.stdout.on('data', (d: Buffer) => out.push(d));
    child.stderr.on('data', (d) => {
      err += d;
    });
    child.on('error', reject);
    child.on('close', (code) =>
      code === 0 || (code !== null && o.okCodes?.includes(code))
        ? resolve(Buffer.concat(out).toString('utf8'))
        : reject(new Error(`${cmd.join(' ')} exited ${code}: ${err.trim().slice(-2000)}`)),
    );
  });
}

/**
 * Builds a root-module tool for the host once. A `GOOS=darwin go tool x` cannot exec on Linux, so
 * foreign-OS analysis runs this host binary with `GOOS` set instead.
 */
export async function buildHostTool(pkg: string): Promise<{ bin: string; cleanup: () => void }> {
  const dir = mkdtempSync(join(tmpdir(), 'gotool-'));
  const bin = join(dir, pkg.split('/').pop() ?? 'tool');
  await run(['go', 'build', '-o', bin, pkg], { cwd: ROOT });
  return { bin, cleanup: () => rmSync(dir, { recursive: true, force: true }) };
}

/** OS passes for one module: native, plus darwin without cgo for the root's darwin-only files. */
export function osPasses(
  dir: string,
): { label: string; env: Record<string, string>; tags: string[] }[] {
  const passes = [{ label: 'linux', env: {}, tags: [] as string[] }];
  // wails' buildguard needs `purego` when cgo is off; cgo-only darwin files stay unanalysed.
  if (dir === '.') passes.push({ label: 'darwin', env: { GOOS: 'darwin' }, tags: ['purego'] });
  return passes;
}
