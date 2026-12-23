#!/usr/bin/env bun
/**
 * `bun run lint:all`: every lint member, concurrently, output printed per member when it ends.
 *
 * bun scripts/lint-all.ts [--full] [member...]
 *
 * A member whose inputs hash to a green receipt is skipped: it would only repeat that run. See
 * `lintStamp.ts` for the digest and the receipt store. The pre-push hook runs under stamps too;
 * `--full`, `KIRA_LINT_FULL=1` and `CI` ignore them. Phase freezes and batches use
 * `bun run lint:all:full`. `KIRA_LINT_JOBS` sets how many members run at once.
 */
import { GENERATED, isFull, type Member, runSet } from './lintStamp';

const NO_GO_INPUT = /^(docs|site|apps\/kira-space-gpui)\//;
const NO_NATIVE = /\.(go|rs)$|(^|\/)(go\.(mod|sum)|Cargo\.(toml|lock))$/;

// Start order, slowest first, so the job cap leaves the long members the most overlap.
const MEMBERS: Member[] = [
  {
    name: 'rules',
    cmd: 'bun run lint:rules',
    installed: true,
    go: true,
    history: true,
    ignored: GENERATED,
  },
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
  {
    name: 'cycles',
    cmd: 'bun run lint:cycles',
    skips: NO_NATIVE,
    installed: true,
    ignored: GENERATED,
  },
  {
    name: 'go',
    cmd: 'bun run lint:go',
    skips: NO_GO_INPUT,
    go: true,
  },
  {
    name: 'dead',
    cmd: 'bun run lint:dead',
    skips: NO_NATIVE,
    installed: true,
    ignored: GENERATED,
  },
  { name: 'biome', cmd: 'node_modules/.bin/biome check .', skips: NO_NATIVE, installed: true },
];

async function main(argv: string[]): Promise<number> {
  return runSet({
    label: 'lint:all',
    members: MEMBERS,
    asked: argv.filter((a) => !a.startsWith('--')),
    own: ['scripts/lint-all.ts'],
    full: isFull(argv),
  });
}

if (import.meta.main) process.exit(await main(process.argv.slice(2)));
