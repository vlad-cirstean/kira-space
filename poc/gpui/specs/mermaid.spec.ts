// The GPUI Mermaid view (examples/mermaid): merman's SVG rasterised by GPUI, read back from the
// window's pixels on a private X display. Theme colours come from the app tokens.

import { afterAll, afterEach, beforeAll, expect, test } from 'bun:test';
import { mkdirSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import type { App, NodeInfo } from './driver';
import { channelGap, type Image, px, type Rgb } from './image';
import { Display, SCALE } from './xvfb';

const SHOTS = join(import.meta.dir, '../shots');
const DATA = join(import.meta.dir, '../examples/mermaid/testdata');
const CSS = readFileSync(join(import.meta.dir, '../../../packages/theme/src/tokens.css'), 'utf8');

const token = (name: string): Rgb => {
  let value = CSS.match(new RegExp(`--kira-${name}:\\s*([^;]+);`))?.[1]?.trim() ?? '';
  for (
    let ref = value.match(/^var\(--kira-(.+)\)$/);
    ref;
    ref = value.match(/^var\(--kira-(.+)\)$/)
  ) {
    value = CSS.match(new RegExp(`--kira-${ref[1]}:\\s*([^;]+);`))?.[1]?.trim() ?? '';
  }
  if (!/^#[0-9a-f]{6}/i.test(value)) throw new Error(`token ${name} is ${value}`);
  return [1, 3, 5].map((i) => Number.parseInt(value.slice(i, i + 2), 16)) as Rgb;
};
const DEFAULT = {
  fill: token('bg-elevated'),
  line: token('fg-muted'),
  text: token('fg'),
  border: token('border'),
};
const ALT = {
  fill: token('select'),
  line: token('ok'),
  text: token('warn'),
  border: token('error'),
};

let display: Display;
let out: string;
let app: App | undefined;

beforeAll(async () => {
  mkdirSync(SHOTS, { recursive: true });
  out = mkdtempSync(join(tmpdir(), 'kira-mermaid-'));
  display = await Display.start();
});
afterEach(async () => {
  await app?.close();
  app = undefined;
});
afterAll(() => {
  display.stop();
  rmSync(out, { recursive: true, force: true });
});

const open = async (files: string[], options: string[] = []): Promise<App> => {
  app = await display.launch(
    'mermaid',
    [...options, '--out', out, ...files.map((f) => join(DATA, f))],
    { KIRA_POC_WINDOW: '1200x900' },
  );
  return app;
};
/** The diagram or the error the view settled on. */
const settled = async (a: App): Promise<NodeInfo> => {
  const end = Date.now() + 30_000;
  for (;;) {
    const found = (await a.find('diagram')) ?? (await a.find('error'));
    if (found) return found;
    if (Date.now() > end) throw new Error(`nothing drawn\n${a.log.join('\n')}`);
    await new Promise((done) => setTimeout(done, 50));
  }
};
/** Pixels of the node's box within `gap` per channel of `colour`; the limit is 8. */
const count = (image: Image, node: NodeInfo, colour: Rgb, gap = 8): number => {
  let n = 0;
  const right = Math.min(image.w, (node.x + node.w) * SCALE);
  const bottom = Math.min(image.h, (node.y + node.h) * SCALE);
  for (let y = Math.floor(node.y * SCALE); y < bottom; y++) {
    for (let x = Math.floor(node.x * SCALE); x < right; x++) {
      if (channelGap(px(image, x, y), colour) <= gap) n++;
    }
  }
  return n;
};
const drawn = async (a: App, shot: string): Promise<[NodeInfo, Image]> => {
  const node = await settled(a);
  expect(node.id).toBe('diagram');
  await a.frame();
  return [node, display.shot(join(SHOTS, `mermaid-${shot}.png`))];
};

const DIAGRAMS = ['flowchart', 'sequence', 'class', 'state', 'er', 'journey'];

for (const [theme, colours, other] of [
  ['default', DEFAULT, ALT],
  ['alt', ALT, DEFAULT],
] as const) {
  test(`fill, line and text follow the ${theme} theme`, async () => {
    const a = await open(
      DIAGRAMS.map((d) => `${d}.mmd`),
      ['--theme', theme],
    );
    for (const [i, name] of DIAGRAMS.entries()) {
      if (i > 0) await a.press('right');
      await a.frame();
      await a.node('diagram').waitVisible();
      const [node, image] = await drawn(a, `${name}-${theme}`);
      expect(node.text).toBe(`${name}.mmd`);
      // The journey chart colours its sections from mermaid's own scale; text and lines follow.
      const roles = name === 'journey' ? (['text'] as const) : (['fill', 'line', 'text'] as const);
      // Mermaid draws sequence lifelines in the border colour and signals in the text colour.
      const colour = (r: (typeof roles)[number]) =>
        colours[name === 'sequence' && r === 'line' ? 'border' : r];
      // The default fill is within 8 of the background, so fill is matched tighter.
      const found = (r: (typeof roles)[number]) =>
        count(image, node, colour(r), r === 'fill' ? 2 : 8);
      const counts = roles.map((r) => `${r}=${found(r)}`);
      console.log(`${theme} ${name} ${node.attrs.pixelWidth}x${node.attrs.pixelHeight} ${counts}`);
      for (const role of roles) {
        expect({ name, role, found: found(role) > 30 }).toEqual({
          name,
          role,
          found: true,
        });
      }
      expect(count(image, node, other.text)).toBe(0);
    }
  }, 120_000);
}

test('zoom 2 rasterises again at twice the pixels', async () => {
  const a = await open(['flowchart.mmd']);
  const [one] = await drawn(a, 'zoom-1');
  await a.press('=');
  await a.frame();
  const [two] = await drawn(a, 'zoom-2');
  for (const side of ['pixelWidth', 'pixelHeight']) {
    expect(Math.abs(Number(two.attrs[side]) - 2 * Number(one.attrs[side]))).toBeLessThanOrEqual(2);
  }
}, 60_000);

test('an init directive cannot override the theme', async () => {
  const a = await open(['init.mmd']);
  const [node, image] = await drawn(a, 'init');
  expect(count(image, node, DEFAULT.fill, 2)).toBeGreaterThan(30);
  for (const colour of [
    [255, 0, 0],
    [0, 255, 0],
    [255, 255, 255],
  ] as Rgb[]) {
    expect(count(image, node, colour)).toBe(0);
  }
}, 60_000);

test('a diagram naming a local file draws without it', async () => {
  const a = await open(['image.mmd']);
  const [node] = await drawn(a, 'image');
  expect(node.text).toBe('image.mmd');
  const svg = readFileSync(join(out, 'image.out.svg'), 'utf8');
  expect(svg).not.toContain('<image');
  expect(svg).not.toContain('/etc/hostname');
  expect(svg).toContain('local file');
}, 60_000);

test('an svg naming a local file is refused, bad input shows its error, the view lives', async () => {
  const a = await open(['image.svg', 'bad.mmd', 'flowchart.mmd']);
  const refused = await settled(a);
  expect(refused.id).toBe('error');
  expect(refused.text).toContain('<image>');
  display.shot(join(SHOTS, 'mermaid-refused.png'));
  await a.press('right');
  await a.frame();
  const bad = await settled(a);
  expect(bad.id).toBe('error');
  expect(bad.text.length).toBeGreaterThan(0);
  console.log(`bad input: ${bad.text}`);
  display.shot(join(SHOTS, 'mermaid-bad.png'));
  await a.press('right');
  await a.frame();
  await a.node('diagram').waitVisible();
}, 60_000);
