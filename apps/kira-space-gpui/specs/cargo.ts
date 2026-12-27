// Specs build through `scripts/cargo.sh`, never plain cargo: see that script.

import { execFileSync } from 'node:child_process';
import { resolve } from 'node:path';

const SCRIPT = resolve(__dirname, '../../../scripts/cargo.sh');
const cwd = resolve(__dirname, '..');

export const buildCrate = (crate: string, env: NodeJS.ProcessEnv, extra: string[] = []): void => {
  execFileSync('sh', [SCRIPT, 'build', '--locked', '-p', `${crate}@0.0.0`, ...extra], {
    cwd,
    env,
    stdio: ['ignore', 'ignore', 'inherit'],
  });
};

/** A built binary. Its name is shared between worktrees, so build right before running it. */
export const binary = (crate: string, env: NodeJS.ProcessEnv = process.env): string =>
  resolve(
    execFileSync('sh', [SCRIPT, 'target-dir'], { cwd, env, encoding: 'utf8' }).trim(),
    'debug',
    crate,
  );
