// The look of the web app against GPUI, from the dumps one spec writes on each driver (`look` of
// `packages/workbench/src/testing/ui/look.ts`; the run is in the workspace README):
//
//   bun apps/kira-space-gpui/specs/look/compare.ts
//     [--only <state regex>] [--pictures] [--dir <dir>]
//
// Writes `report.md` and `findings.json` there and exits 1 when a value differs without a row in
// `accepted.ts`, a row matches nothing, or a state of `states.ts` lacks a dump. `--pictures` puts
// each pair of PNGs side by side (web left), with ImageMagick. `--self-check` proves the compare
// finds what it is seeded with.
//
// `--baseline [--drawn]` holds the GPUI dumps of `<dir>` against the committed ones (`baseline.ts`)
// instead of the web app; `KIRA_LOOK=update` rewrites those. `--drawn` looks only at the states
// the run drew.
//
// `--before <dir>` lists each value that changed since an earlier GPUI run, whose dumps `<dir>`
// holds (copy them out first: a run empties its side), with the same limits.

import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, readdirSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { parseArgs } from 'node:util';
import { runBaseline, runBefore } from './baseline';
import { compareTrees, type Finding } from './pairs';
import { judge, markdown, type StateCount, summary } from './report';
import { selfCheck } from './selfCheck';
import { SCREENS, STATES } from './states';
import { type Dump, reduce } from './tree';

const out = (text: string) => process.stdout.write(`${text}\n`);
const ROOT = resolve(import.meta.dir, '../../../..');
const SIDES = ['web', 'gpui'] as const;

const { values } = parseArgs({
  options: {
    baseline: { type: 'boolean', default: false },
    drawn: { type: 'boolean', default: false },
    before: { type: 'string' },
    dir: { type: 'string', default: join(ROOT, 'node_modules/.cache/kira-look') },
    only: { type: 'string' },
    pictures: { type: 'boolean', default: false },
    'self-check': { type: 'boolean', default: false },
  },
});

if (values['self-check']) {
  const failures = await selfCheck();
  out(failures.length > 0 ? failures.join('\n') : 'self-check passed');
  process.exit(failures.length > 0 ? 1 : 0);
}

const dir = resolve(values.dir);
const namesOf = (side: string) =>
  existsSync(join(dir, side))
    ? readdirSync(join(dir, side)).flatMap((file) =>
        file.endsWith('.json') ? [file.slice(0, -'.json'.length)] : [],
      )
    : [];

const only = values.only ? new RegExp(values.only) : null;
const gpuiOnly = values.baseline || values.before !== undefined;
const dumped = (gpuiOnly ? (['gpui'] as const) : SIDES).flatMap(namesOf);
if (dumped.length === 0) {
  out(`no dumps under ${dir}`);
  process.exit(1);
}
const states = [...new Set([...STATES, ...dumped])]
  .filter((state) => only?.test(state) ?? true)
  .sort();

const dumpOf = async (side: string, state: string): Promise<Dump | null> => {
  const file = Bun.file(join(dir, side, `${state}.json`));
  return (await file.exists()) ? ((await file.json()) as Dump) : null;
};

if (values.before !== undefined) {
  const failed = await runBefore({
    before: resolve(values.before),
    dumped,
    dumpOf: (state) => dumpOf('gpui', state),
    only,
    report: join(dir, 'before.md'),
    out,
  });
  process.exit(failed ? 1 : 0);
}

if (values.baseline) {
  const failed = await runBaseline({
    dumped,
    dumpOf: (state) => dumpOf('gpui', state),
    only,
    drawn: values.drawn,
    update: process.env.KIRA_LOOK === 'update',
    report: join(dir, 'baseline.md'),
    out,
  });
  process.exit(failed ? 1 : 0);
}

const findings: Finding[] = [];
const counts: StateCount[] = [];
const missing: { state: string; side: string }[] = [];
const unsettled: string[] = [];
for (const state of states) {
  const [web, gpui] = [await dumpOf('web', state), await dumpOf('gpui', state)];
  const whole = { state, testid: '(state)', attrs: {} };
  if (!STATES.includes(state)) findings.push({ ...whole, prop: 'listed', web: 'no', gpui: 'no' });
  if (!web) missing.push({ state, side: 'web' });
  if (!gpui) missing.push({ state, side: 'GPUI' });
  if (!web || !gpui) continue;
  if (web.unsettled) unsettled.push(state);
  const [left, right] = [reduce(web), reduce(gpui)];
  const compared = compareTrees(state, left.root, right.root);
  findings.push(...compared.findings);
  counts.push({
    state,
    nodes: compared.nodes,
    values: compared.values,
    differ: compared.findings.length,
    unmeasured: [...(web.unnamed ?? []), ...left.skipped.map((id) => `[data-testid=${id}]`)],
  });
}

let unpictured = 0;
if (values.pictures) {
  mkdirSync(join(dir, 'side'), { recursive: true });
  for (const state of states) {
    const pair = SIDES.map((side) => join(dir, side, `${state}.png`));
    if (!pair.every((file) => existsSync(file))) {
      const screen = SCREENS.includes(state);
      if (screen) unpictured += 1;
      out(`no picture pair: ${state}${screen ? ' (a screen to read)' : ''}`);
      continue;
    }
    const [web, gpui] = pair as [string, string];
    const rule = ['(', '-size', '16x16', 'xc:#ff00ff', ')'];
    execFileSync('convert', [web, ...rule, gpui, '+append', join(dir, 'side', `${state}.png`)]);
  }
}

const judged = judge(
  findings,
  counts.map((found) => found.state),
  !only,
);
const report = { judged, states: counts, missing, unsettled };
await Bun.write(join(dir, 'report.md'), markdown(report));
await Bun.write(join(dir, 'findings.json'), JSON.stringify(judged.failed));
for (const { state, side } of missing) out(`no ${side} dump: ${state}`);
out(`${summary(report)}; ${join(dir, 'report.md')}`);
const failed =
  judged.failed.length + judged.dead.length + missing.length + unsettled.length + unpictured;
process.exit(failed > 0 ? 1 : 0);
