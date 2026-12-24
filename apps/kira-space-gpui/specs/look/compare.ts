// The look of the web app against GPUI, from the dumps one spec writes on each driver (`look` of
// `packages/workbench/src/testing/ui/look.ts`):
//
//   export KIRA_LOOK=$PWD/node_modules/.cache/kira-look   # add KIRA_LOOK_PICTURES=1 for PNGs
//   bun run build:test
//   bunx playwright test --config=apps/kira-space/playwright.config.ts --project=visual
//   sh scripts/test-ui-gpui.sh --project=look
//   bun apps/kira-space-gpui/specs/look/compare.ts [--only <state regex>] [--pictures] [--dir <dir>]
//
// Writes `report.md` there and exits 1 when a value differs without a row in `accepted.ts`, or a row
// matches nothing. `--pictures` puts each pair of PNGs side by side (web left), with ImageMagick.
// `--self-check` proves the compare finds what it is seeded with.

import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, readdirSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { parseArgs } from 'node:util';
import { diff, type Finding } from './diff';
import { judge, markdown } from './report';
import { selfCheck } from './selfCheck';
import { type Dump, reduce } from './tree';

const out = (text: string) => process.stdout.write(`${text}\n`);
const ROOT = resolve(import.meta.dir, '../../../..');

const { values } = parseArgs({
  options: {
    dir: { type: 'string', default: join(ROOT, 'node_modules/.cache/kira-look') },
    only: { type: 'string' },
    pictures: { type: 'boolean', default: false },
    'self-check': { type: 'boolean', default: false },
  },
});

if (values['self-check']) {
  const failures = selfCheck();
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
const states = [...new Set([...namesOf('web'), ...namesOf('gpui')])]
  .filter((state) => only?.test(state) ?? true)
  .sort();
if (states.length === 0) {
  out(`no dumps under ${dir}`);
  process.exit(1);
}

const dumpOf = async (side: string, state: string): Promise<Dump | null> => {
  const file = Bun.file(join(dir, side, `${state}.json`));
  return (await file.exists()) ? ((await file.json()) as Dump) : null;
};

const findings: Finding[] = [];
const compared: string[] = [];
for (const state of states) {
  const web = await dumpOf('web', state);
  const gpui = await dumpOf('gpui', state);
  if (!web || !gpui) {
    const missing = { state, testid: '(state)', attrs: {}, prop: 'present' };
    findings.push({ ...missing, web: web ? 'yes' : 'no', gpui: gpui ? 'yes' : 'no' });
    continue;
  }
  const base = web.base ?? '#000000';
  findings.push(...diff(state, reduce(web, base), reduce(gpui, base)));
  compared.push(state);
}

if (values.pictures) {
  mkdirSync(join(dir, 'side'), { recursive: true });
  for (const state of states) {
    const pair = ['web', 'gpui'].map((side) => join(dir, side, `${state}.png`));
    if (!pair.every((file) => existsSync(file))) continue;
    const target = join(dir, 'side', `${state}.png`);
    const [web, gpui] = pair as [string, string];
    const rule = ['(', '-size', '16x16', 'xc:#ff00ff', ')'];
    execFileSync('convert', [web, ...rule, gpui, '+append', target]);
  }
}

const judged = judge(findings, compared);
await Bun.write(join(dir, 'report.md'), markdown(judged, compared));
out(
  `${compared.length} states: ${judged.failed.length} values differ, ${judged.accepted.length} accepted, ${judged.dead.length} dead rows; ${join(dir, 'report.md')}`,
);
process.exit(judged.failed.length > 0 || judged.dead.length > 0 ? 1 : 0);
