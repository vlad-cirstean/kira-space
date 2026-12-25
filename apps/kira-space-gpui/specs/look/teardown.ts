// Ends a look run that was asked for the committed baseline: `KIRA_LOOK=baseline` compares what the
// run drew against it, `KIRA_LOOK=update` rewrites it. A throw fails the run.

import { execFileSync } from 'node:child_process';
import { resolve } from 'node:path';

export default function lookTeardown(): void {
  const { KIRA_LOOK: dir, KIRA_LOOK_BASELINE: mode } = process.env;
  if (!dir || !mode) return;
  execFileSync('bun', [resolve(__dirname, 'compare.ts'), '--baseline', '--drawn', '--dir', dir], {
    stdio: 'inherit',
    env: { ...process.env, KIRA_LOOK: mode },
  });
}
