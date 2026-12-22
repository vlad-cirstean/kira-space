// Web app against GPUI: same data, window size, scale and fonts. The web side is
// shots/compare/web-*.png and web-metrics-*.json from the Playwright capture
// (apps/kira-space/tests/screenshots/gpui-reference.shot.ts). The GPUI side is measured here
// through the hook (grid) and from pixels (console, same function on both images), then joined.
// Writes gpui-metrics.json, compare.md and side-*.png (web left, GPUI right) into shots/compare.
// Exit 1 when a measured value differs and is not in ACCEPTED with a reason.

import { mkdirSync } from 'node:fs';
import { type App, launch, type NodeInfo } from './driver';

const ROOT = `${import.meta.dir}/..`;
const DIR = `${ROOT}/shots/compare`;
const SCRIPT = `${ROOT}/scripts/run-headless.sh`;
const SPIKE = `${ROOT}/examples/grid/testdata/spike-grid.json`;
const CONSOLE = `${ROOT}/examples/editor/testdata/console.sql`;
const SCALE = 2;
const TOLERANCE = 1;

interface Value {
  state: string;
  node: string;
  prop: string;
  web: string | number | null;
  gpui: string | number | null;
}

interface Row extends Value {
  delta: number | null;
  status: 'ok' | 'accepted' | 'FAIL';
  reason: string;
}

// Differences kept on purpose. Each has a reason; anything else fails the run.
const ACCEPTED: { match: (v: Value) => boolean; reason: string }[] = [
  {
    match: (v) => v.node.endsWith(' PK') && v.prop.startsWith('text '),
    reason:
      'web keeps room right of the PK badge for the sort arrows; the GPUI grid has no sort, so the badge sits at the cell padding',
  },
  {
    match: (v) => v.node === 'grid-cell:0:col1' && v.prop === 'present',
    reason: 'web keeps the cell element under the open editor; GPUI swaps the cell for the editor',
  },
  {
    match: (v) =>
      v.state === 'console' &&
      v.prop === 'first token colour' &&
      v.web !== null &&
      ['#778899', '#ff1bff'].includes(String(v.web)),
    reason:
      'Monaco vs-dark defaults the app theme does not override (operators and join/in `#778899`, function names `#ff00ff`); GPUI keeps the app syntax tokens',
  },
  {
    match: (v) => v.state === 'console' && v.node === 'line 14' && v.prop === 'number colour',
    reason:
      'Monaco paints the active line number `#c6c6c6` (its default); GPUI paints it with `fg`',
  },
];

const out = (text: string) => process.stdout.write(`${text}\n`);

const run = async (cmd: string[], env: Record<string, string> = {}): Promise<string> => {
  const proc = Bun.spawn(cmd, {
    stdout: 'pipe',
    stderr: 'pipe',
    env: { ...process.env, ...env },
  });
  const [out, err, code] = await Promise.all([
    new Response(proc.stdout).text(),
    new Response(proc.stderr).text(),
    proc.exited,
  ]);
  if (code !== 0 && !cmd.includes('compare')) throw new Error(`${cmd.join(' ')}\n${out}${err}`);
  return out + err;
};

const hex = (css: string | null | undefined): string | null => {
  const m = css?.match(/rgba?\((\d+), (\d+), (\d+)(?:, ([\d.]+))?\)/);
  if (!m || Number(m[4] ?? 1) === 0) return null;
  return `#${[m[1], m[2], m[3]].map((v) => Number(v).toString(16).padStart(2, '0')).join('')}`;
};

// ---------- web side ----------

interface WebText {
  text: string;
  rect: { x: number; y: number; w: number; h: number };
  fontSize: number;
  color: string;
}
interface WebNode {
  id: string;
  rect: { x: number; y: number; w: number; h: number };
  background: string;
  texts: WebText[];
}
type WebState = { region: { w: number; h: number }; nodes: WebNode[] };

// ---------- grid ----------

interface GridCase {
  state: string;
  web: string;
  png: string;
  args: string[];
  window: string;
}

const GRID_CASES: GridCase[] = [
  { state: 'grid', web: 'grid', png: 'grid', args: [], window: '746x440' },
  {
    state: 'grid-selection',
    web: 'gridSelection',
    png: 'grid-selection',
    args: ['--select', '0,0:2,1'],
    window: '746x440',
  },
  {
    state: 'grid-editor',
    web: 'gridEditor',
    png: 'grid-editor',
    args: ['--edit', '0,3'],
    window: '746x258',
  },
];

const gridArgs = (extra: string[]) => ['--fixture', SPIKE, '--no-status', ...extra];
const shotEnv = (window: string) => ({ KIRA_POC_WINDOW: window, KIRA_POC_NO_HOVER: '1' });

const pick = (list: NodeInfo[], id: string) => list.find((n) => n.id === id);

const compareGrid = async (c: GridCase, web: WebState): Promise<Value[]> => {
  const app: App = await launch('grid', gridArgs(c.args), shotEnv(c.window));
  const values: Value[] = [];
  try {
    await app.frame();
    const list = await app.nodes('grid-');
    const editor = await app.find('cell-editor');
    if (editor) list.push(editor);
    const push = (node: string, prop: string, w: Value['web'], g: Value['gpui']) =>
      values.push({ state: c.state, node, prop, web: w, gpui: g });
    for (const wn of web.nodes) {
      const g = pick(list, wn.id);
      push(wn.id, 'present', 'yes', g ? 'yes' : 'no');
      if (!g) continue;
      push(wn.id, 'y', wn.rect.y, g.y);
      if (wn.id === 'cell-editor') {
        push(wn.id, 'x', wn.rect.x, g.x);
        push(wn.id, 'w', wn.rect.w, g.w);
        push(wn.id, 'h', wn.rect.h, g.h);
      } else if (wn.id.startsWith('grid-header:')) {
        push(wn.id, 'h', wn.rect.h, g.h);
      }
      push(wn.id, 'background', hex(wn.background), g.background);
      const parts = [pick(list, `${wn.id}/text`), pick(list, `${wn.id}/badge`)];
      wn.texts.forEach((wt, i) => {
        const gt = parts[i];
        const name = i === 0 ? wn.id : `${wn.id} PK`;
        push(name, 'text', wt.text, gt?.text ?? null);
        if (!gt) return;
        push(name, 'text x', wt.rect.x, gt.x);
        push(name, 'text right', wt.rect.x + wt.rect.w, gt.x + gt.w);
        push(name, 'text centre y', wt.rect.y + wt.rect.h / 2, gt.y + gt.h / 2);
        push(name, 'font size', wt.fontSize, gt.fontSize);
        push(name, 'colour', hex(wt.color), gt.color);
      });
    }
  } finally {
    await app.close();
  }
  return values;
};

// ---------- console (pixels, same function on both images) ----------

interface Image {
  w: number;
  h: number;
  data: Uint8Array;
}

const readImage = async (path: string): Promise<Image> => {
  const [w, h] = (await run(['identify', '-format', '%w %h', path])).split(' ').map(Number);
  const proc = Bun.spawn(['convert', path, '-depth', '8', 'rgb:-'], { stdout: 'pipe' });
  const data = new Uint8Array(await new Response(proc.stdout).arrayBuffer());
  return { w: w as number, h: h as number, data };
};

const px = (img: Image, x: number, y: number): [number, number, number] => {
  const i = (y * img.w + x) * 3;
  return [img.data[i] as number, img.data[i + 1] as number, img.data[i + 2] as number];
};
const diff = (a: number[], b: number[]) =>
  Math.max(
    Math.abs((a[0] as number) - (b[0] as number)),
    Math.abs((a[1] as number) - (b[1] as number)),
    Math.abs((a[2] as number) - (b[2] as number)),
  );
const toHex = (c: number[]) => `#${c.map((v) => v.toString(16).padStart(2, '0')).join('')}`;

const INK = 40;
const LINES = 14;
const LINE_H = 18;
const TOP = 8;
const NUMBER_ZONE = 40;
const SCROLLBAR_ZONE = 700;

interface LineInk {
  numRight: number | null;
  numColour: string | null;
  textLeft: number | null;
  tokenColour: string | null;
  inkTop: number | null;
}

// Positions in CSS px (image is SCALE times larger). Band of line i is TOP + LINE_H * i.
const measureLine = (img: Image, bg: number[], i: number): LineInk => {
  const y0 = (TOP + LINE_H * i) * SCALE;
  const y1 = y0 + LINE_H * SCALE;
  let numRight: number | null = null;
  let textLeft: number | null = null;
  let inkTop: number | null = null;
  // Subpixel text puts a different coverage in each channel, so the colour is the per-channel
  // maximum over the glyph pixels (light text on a dark ground).
  const num = [...bg];
  const tok = [...bg];
  const lift = (to: number[], c: number[]) => {
    for (let k = 0; k < 3; k++) to[k] = Math.max(to[k] as number, c[k] as number);
  };
  for (let x = 0; x < img.w; x++) {
    for (let y = y0; y < y1; y++) {
      const c = px(img, x, y);
      const d = diff(c, bg);
      if (d <= INK) continue;
      const css = x / SCALE;
      if (css < NUMBER_ZONE) {
        numRight = Math.max(numRight ?? 0, (x + 1) / SCALE);
        inkTop = Math.min(inkTop ?? 1e9, y / SCALE);
        lift(num, c);
      } else if (css < SCROLLBAR_ZONE) {
        textLeft ??= css;
        if (css < textLeft + 7) lift(tok, c);
      }
    }
  }
  return {
    numRight,
    numColour: numRight === null ? null : toHex(num),
    textLeft,
    tokenColour: textLeft === null ? null : toHex(tok),
    inkTop,
  };
};

const measureConsole = async (path: string) => {
  const img = await readImage(path);
  const bg = px(img, img.w - 4, 4);
  return {
    size: `${img.w / SCALE}x${img.h / SCALE}`,
    background: toHex(bg),
    lines: Array.from({ length: LINES }, (_, i) => measureLine(img, bg, i)),
  };
};

const compareConsole = async (): Promise<{ values: Value[]; gpui: unknown }> => {
  const web = await measureConsole(`${DIR}/web-console.png`);
  const gpui = await measureConsole(`${DIR}/gpui-console.png`);
  const values: Value[] = [];
  const push = (node: string, prop: string, w: Value['web'], g: Value['gpui']) =>
    values.push({ state: 'console', node, prop, web: w, gpui: g });
  push('console', 'image size', web.size, gpui.size);
  push('console', 'background', web.background, gpui.background);
  web.lines.forEach((w, i) => {
    const g = gpui.lines[i] as LineInk;
    const name = `line ${i + 1}`;
    push(name, 'number right', w.numRight, g.numRight);
    push(name, 'number top', w.inkTop, g.inkTop);
    push(name, 'number colour', w.numColour, g.numColour);
    push(name, 'text left', w.textLeft, g.textLeft);
    push(name, 'first token colour', w.tokenColour, g.tokenColour);
  });
  return { values, gpui };
};

// ---------- join ----------

const judge = (v: Value): Row => {
  const num = typeof v.web === 'number' && typeof v.gpui === 'number';
  const delta = num ? Math.round(((v.gpui as number) - (v.web as number)) * 100) / 100 : null;
  const equal = num ? Math.abs(delta as number) <= TOLERANCE : v.web === v.gpui;
  if (equal) return { ...v, delta, status: 'ok', reason: '' };
  const accepted = ACCEPTED.find((a) => a.match(v));
  return accepted
    ? { ...v, delta, status: 'accepted', reason: accepted.reason }
    : { ...v, delta, status: 'FAIL', reason: '' };
};

const table = (rows: Row[]): string => {
  const out = [
    '| state | node | property | web | GPUI | delta | status |',
    '|---|---|---|---|---|---|---|',
  ];
  for (const r of rows) {
    const status = r.status === 'accepted' ? `accepted: ${r.reason}` : r.status;
    out.push(
      `| ${r.state} | ${r.node} | ${r.prop} | ${r.web} | ${r.gpui} | ${r.delta ?? ''} | ${status} |`,
    );
  }
  return out.join('\n');
};

const side = async (name: string) => {
  await run([
    'montage',
    `${DIR}/web-${name}.png`,
    `${DIR}/gpui-${name}.png`,
    '-tile',
    '2x1',
    '-geometry',
    '+8+0',
    '-background',
    '#808080',
    `${DIR}/side-${name}.png`,
  ]);
  const out = await run([
    'compare',
    '-metric',
    'AE',
    '-fuzz',
    '10%',
    `${DIR}/web-${name}.png`,
    `${DIR}/gpui-${name}.png`,
    'null:',
  ]);
  return `${name}: ${out.trim()} differing pixels at fuzz 10% (info only)`;
};

mkdirSync(DIR, { recursive: true });
const webGrid = (await Bun.file(`${DIR}/web-metrics-grid.json`).json()) as Record<string, WebState>;

const values: Value[] = [];
const notes: string[] = [];
for (const c of GRID_CASES) {
  await run(['sh', SCRIPT, 'grid', `compare/gpui-${c.png}`, '--', ...gridArgs(c.args)], {
    ...shotEnv(c.window),
  });
  values.push(...(await compareGrid(c, webGrid[c.web] as WebState)));
  notes.push(await side(c.png));
}
await run(
  ['sh', SCRIPT, 'editor', 'compare/gpui-console', '--', '--file', CONSOLE, '--keys', 'ctrl-end'],
  shotEnv('746x474'),
);
const consoleResult = await compareConsole();
values.push(...consoleResult.values);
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
