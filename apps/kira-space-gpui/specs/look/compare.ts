// The GPUI look, from the dumps a run writes (`look` of
// `packages/workbench/src/testing/ui/look.ts`; the run is in the workspace README):
//
//   bun apps/kira-space-gpui/specs/look/compare.ts --baseline [--drawn] [--only <state regex>]
//   bun apps/kira-space-gpui/specs/look/compare.ts --before <dir> [--only <state regex>]
//   bun apps/kira-space-gpui/specs/look/compare.ts --self-check
//
// `--baseline` holds the dumps of `<dir>` (`--dir`) against the committed ones (`baseline.ts`);
// `KIRA_LOOK=update` rewrites those. `--drawn` looks only at the states the run drew. A state of
// `states.ts` without a dump is a finding.
//
// `--before <dir>` lists each value that changed since an earlier run, whose dumps `<dir>` holds
// (copy them out first: a run empties its side), with the same limits.
//
// `--self-check` proves the compare finds what it is seeded with.

import { existsSync, readdirSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { parseArgs } from 'node:util';
import { runBaseline, runBefore } from './baseline';
import { selfCheck } from './selfCheck';
import type { Dump } from './tree';

const out = (text: string) => process.stdout.write(`${text}\n`);
const ROOT = resolve(import.meta.dir, '../../../..');

const { values } = parseArgs({
  options: {
    baseline: { type: 'boolean', default: false },
    drawn: { type: 'boolean', default: false },
    before: { type: 'string' },
    dir: { type: 'string', default: join(ROOT, 'node_modules/.cache/kira-look') },
    only: { type: 'string' },
    'self-check': { type: 'boolean', default: false },
  },
});

if (values['self-check']) {
  const failures = await selfCheck();
  out(failures.length > 0 ? failures.join('\n') : 'self-check passed');
  process.exit(failures.length > 0 ? 1 : 0);
}
if (!values.baseline && values.before === undefined) {
  out('name a mode: --baseline, --before <dir> or --self-check');
  process.exit(1);
}

const dir = resolve(values.dir);
const side = join(dir, 'gpui');
const dumped = existsSync(side)
  ? readdirSync(side).flatMap((file) =>
      file.endsWith('.json') ? [file.slice(0, -'.json'.length)] : [],
    )
  : [];
if (dumped.length === 0) {
  out(`no dumps under ${dir}`);
  process.exit(1);
}

const only = values.only ? new RegExp(values.only) : null;
const dumpOf = async (state: string): Promise<Dump | null> => {
  const file = Bun.file(join(side, `${state}.json`));
  return (await file.exists()) ? ((await file.json()) as Dump) : null;
};

const failed =
  values.before !== undefined
    ? await runBefore({
        before: resolve(values.before),
        dumped,
        dumpOf,
        only,
        report: join(dir, 'before.md'),
        out,
      })
    : await runBaseline({
        dumped,
        dumpOf,
        only,
        drawn: values.drawn,
        update: process.env.KIRA_LOOK === 'update',
        report: join(dir, 'baseline.md'),
        out,
      });
process.exit(failed ? 1 : 0);
