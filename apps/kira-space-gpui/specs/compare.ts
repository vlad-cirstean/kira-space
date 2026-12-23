// Web app against GPUI: same data, window size, scale and fonts. The web side is
// shots/compare/web-*.png and web-metrics-*.json from the Playwright capture
// (apps/kira-space/tests/screenshots/gpui-reference.shot.ts). The GPUI side is measured here
// through the hook (grid) and from pixels (console, same function on both images), then joined.
// Writes gpui-metrics.json, compare.md and side-*.png (web left, GPUI right) into shots/compare.
// Exit 1 when a measured value differs and is not in ACCEPTED with a reason.
// Needs lavapipe, Xvfb and ImageMagick: tier B only.

import { mkdirSync } from 'node:fs';
import { runConsoleCase } from './look/console';
import { GRID_CASES, runGridCase, type WebState } from './look/grid';
import { DIR } from './look/paths';
import { judge, out, side, table, type Value } from './look/table';

mkdirSync(DIR, { recursive: true });
const webGrid = (await Bun.file(`${DIR}/web-metrics-grid.json`).json()) as Record<string, WebState>;
const values: Value[] = [];
const notes: string[] = [];
for (const c of GRID_CASES) {
  values.push(...(await runGridCase(c, webGrid[c.web] as WebState)));
  notes.push(await side(c.png));
}
values.push(...(await runConsoleCase()));
notes.push(await side('console'));

const rows = values.map(judge);
await Bun.write(`${DIR}/gpui-metrics.json`, `${JSON.stringify(rows, null, 2)}\n`);
await Bun.write(`${DIR}/compare.md`, `${table(rows)}\n\n${notes.join('\n')}\n`);
const failed = rows.filter((r) => r.status === 'FAIL');
const accepted = rows.filter((r) => r.status === 'accepted');
out(notes.join('\n'));
out(
  `${rows.length} values: ${rows.length - failed.length - accepted.length} ok, ${accepted.length} accepted, ${failed.length} differ`,
);
for (const r of failed) out(`DIFF ${r.state} ${r.node} ${r.prop}: web ${r.web}, GPUI ${r.gpui}`);
process.exit(failed.length > 0 ? 1 : 0);
