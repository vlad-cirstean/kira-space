// Console look cases: pixel measures, one function over the web image and the GPUI image.

import { channelGap, type Image, px, readImage, toHex } from '../image';
import { DIR, ROOT, SCALE, SCRIPT } from './paths';
import { run, type Value } from './table';

const CONSOLE = `${ROOT}/examples/editor/testdata/console.sql`;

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
      const d = channelGap(c, bg);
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
  const img = readImage(path);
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

/** Renders the console on GPUI, then measures it against the web capture. */
export const runConsoleCase = async (): Promise<Value[]> => {
  await run(
    ['sh', SCRIPT, 'editor', 'compare/gpui-console', '--', '--file', CONSOLE, '--keys', 'ctrl-end'],
    { KIRA_POC_WINDOW: '746x474', KIRA_POC_NO_HOVER: '1' },
  );
  return (await compareConsole()).values;
};
