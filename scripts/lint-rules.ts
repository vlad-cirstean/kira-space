#!/usr/bin/env bun
/**
 * `bun run lint:rules`: the repo's rule checks, concurrently, each skipped when its inputs are
 * those of its last green run (stamps and mode flags as in `lintStamp.ts`).
 *
 * bun scripts/lint-rules.ts [--full] [member...]
 *
 * `bun run check:phase` and CI run every member; no git hook runs one.
 * `reads` lists what a member can read; `scripts/` is an input of each, so a changed check always
 * reruns.
 */
import { isFull, type Member, runSet } from './lintStamp';

const SCRIPTS = '|scripts';
const FRONTEND = 'apps/kira-space/frontend';
const reads = (dirs: string): RegExp => new RegExp(`^(${dirs}${SCRIPTS})/|^(${dirs})$`);

// Start order, slowest first.
const MEMBERS: Member[] = [
  {
    name: 'ui-primitives',
    cmd: 'sh scripts/check-ui-primitives.sh',
    reads: reads(`${FRONTEND}|packages`),
  },
  {
    name: 'deps',
    cmd: 'bun run lint:deps',
    reads: /\.(ts|mts|vue|js|json)$|^scripts\//,
    installed: true,
  },
  { name: 'conventions', cmd: 'bun scripts/check-conventions.ts', installed: true },
  {
    name: 'prompts',
    cmd: 'go run ./internal/llmprompts/cmd/checkprompts && bun scripts/checks/prompts.ts',
    reads:
      /\.(go|rs|ts|vue)$|(^|\/)go\.(mod|sum)$|^internal\/llmprompts\/|\/kira-agent-texts\/|^scripts\//,
    go: true,
  },
  {
    name: 'copy',
    cmd: 'bun scripts/copy/check-copy.ts',
    reads: reads(`${FRONTEND}|packages`),
    installed: true,
  },
  {
    name: 'skips',
    cmd: 'bun run lint:skips',
    reads: /\.(go|rs|ts|mts|mjs|js|vue|sh|cjs)$|^scripts\//,
  },
  {
    name: 'class-conflicts',
    cmd: 'bun scripts/check-class-conflicts.ts',
    reads: reads(`${FRONTEND}|packages`),
    installed: true,
  },
  {
    name: 'tokens',
    cmd: 'sh scripts/check-tokens.sh',
    reads: reads(`${FRONTEND}|packages|apps/kira-space-gpui`),
  },
  {
    name: 'gpui-style',
    cmd: 'bun run lint:gpui-style',
    reads: reads('apps/kira-space-gpui|packages/theme'),
  },
  {
    name: 'catalog',
    cmd: 'bun scripts/copy/check-catalog.ts --unused',
    reads: reads('apps|packages|internal'),
  },
  {
    name: 'shortcuts',
    cmd: 'bun scripts/generate-shortcuts.ts --check',
    reads: reads('packages/shared|apps/kira-space-gpui/crates/kira-core'),
    installed: true,
  },
  {
    name: 'ade-colours',
    cmd: 'sh scripts/check-ade-colours.sh',
    reads: reads(`${FRONTEND}/src/ade`),
  },
  { name: 'docs', cmd: 'bun run lint:docs', installed: true, go: true },
  {
    name: 'ledger',
    cmd: 'bun run tests:ledger',
    reads:
      /\.(go|rs)$|(^|\/)(go\.(mod|sum)|Cargo\.toml)$|\/testdata\/|^apps\/kira-space\/tools\/coremap\/|^scripts\//,
    go: true,
  },
];

if (import.meta.main) {
  const argv = process.argv.slice(2);
  process.exit(
    await runSet({
      label: 'lint:rules',
      members: MEMBERS,
      asked: argv.filter((a) => !a.startsWith('--')),
      own: ['scripts/lint-rules.ts'],
      full: isFull(argv),
    }),
  );
}
