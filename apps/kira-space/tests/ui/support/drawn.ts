/** Reads of what a spec claims from the drawn tree. */
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { test } from '@playwright/test';
import type { UiLocator, UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import { driverOf, style } from '@workbench/testing/ui/driver/ops';
import { decodePng } from './png';

const TOKENS = readFileSync(
  resolve(__dirname, '../../../../../packages/theme/src/tokens.css'),
  'utf8',
);

/** A theme token's value as `tokens.css` states it. */
export function token(name: string): string {
  const value = new RegExp(`\\s${name}: ([^;]+);`).exec(TOKENS)?.[1];
  if (!value) throw new Error(`no token ${name}`);
  return value;
}

/** A hex colour token in the form a computed style gives it. */
export function tokenRgb(name: string): string {
  const [r, g, b] = [1, 3, 5].map((at) => Number.parseInt(token(name).slice(at, at + 2), 16));
  return `rgb(${r}, ${g}, ${b})`;
}

/** A day off's drop area draws the diagonal stripes; a workday's does not. */
export async function expectHatch(drop: UiLocator, hatched: boolean): Promise<void> {
  await expect(drop.getByTestId('ade-day-hatch')).toHaveCount(hatched ? 1 : 0);
}

/** How many elements under the plan are drawn as a date gutter: 60px wide, 2px right edge. */
export async function dateGutters(plan: UiLocator): Promise<number> {
  let found = 0;
  for (const node of await plan.locator('[data-testid]').all()) {
    const box = await node.boundingBox();
    if (box?.width === 60 && (await style(node, 'border-right-width')) === '2px') found++;
  }
  return found;
}

/** The gap between the first two rows of a key and value list. */
export async function rowGap(list: UiLocator): Promise<string> {
  const rows = list.getByTestId('key-value-row');
  const top = await rows.nth(0).boundingBox();
  const next = await rows.nth(1).boundingBox();
  return `${(next?.y ?? 0) - ((top?.y ?? 0) + (top?.height ?? 0))}px`;
}

/** A title held to one line and cut with an ellipsis. */
export async function ellipsisLine(
  title: UiLocator,
): Promise<{ textOverflow: string; oneLine: boolean; cut: boolean }> {
  const textOverflow = await style(title, 'text-overflow');
  const height = (await title.boundingBox())?.height ?? 0;
  return {
    textOverflow,
    oneLine: height === Number.parseFloat(await style(title, 'line-height')),
    cut: textOverflow === 'ellipsis',
  };
}

/** The shared 1px keyboard focus ring: the box's own border. */
export async function expectFocusRing(el: UiLocator): Promise<void> {
  const ring = tokenRgb('--kira-focus');
  for (const side of ['top', 'right', 'bottom', 'left']) {
    await expect(el).toHaveCSS(`border-${side}-color`, ring);
    await expect(el).toHaveCSS(`border-${side}-width`, '1px');
  }
}

/** Whether the element matched by `el` holds the keyboard focus now. */
export async function holdsFocus(el: UiLocator): Promise<boolean> {
  try {
    await expect(el).toBeFocused({ timeout: 1 });
    return true;
  } catch {
    return false;
  }
}

/** The chrome type sizes in px, as `tokens.css` derives them from the font size. */
export function typeScale(): { sm: number; md: number; lg: number } {
  const md = Number.parseFloat(token('--kira-font-size'));
  return { sm: md - 1, md, lg: md + 1 };
}

/** The top padding of `el`. A mark states no padding for a card, so it is the gap from its top to
 * `first`, the tallest thing on its first line. */
export async function paddingTop(el: UiLocator, first: UiLocator): Promise<number> {
  const [outer, inner] = await Promise.all([el.boundingBox(), first.boundingBox()]);
  if (!outer || !inner) throw new Error('paddingTop: no box');
  return inner.y - outer.y;
}

/** Device pixels per CSS pixel: the headless window has a scale factor of 2. */
export const PIXEL_RATIO = 2;

/** Whether a label shows the "on" colour, as its drawn text colour. */
export async function expectLit(el: UiLocator, lit: boolean): Promise<void> {
  const assertion = expect.poll(() => style(el, 'color'));
  await (lit ? assertion : assertion.not).toBe(tokenRgb('--kira-state-on'));
}

/** How many pixels of `el`'s box are drawn in exactly the token's colour. */
export async function drawnPixels(page: UiPage, el: UiLocator, name: string): Promise<number> {
  const box = await el.boundingBox();
  if (!box) throw new Error('no box to read pixels from');
  const path = test.info().outputPath(`pixels-${name}.png`);
  await driverOf(page).screenshot(path);
  const { data, width, channels } = decodePng(readFileSync(path));
  const scale = PIXEL_RATIO;
  const want = tokenRgb(name).match(/\d+/g)!.map(Number);
  let hits = 0;
  for (let y = Math.round(box.y * scale); y < (box.y + box.height) * scale; y++) {
    for (let x = Math.round(box.x * scale); x < (box.x + box.width) * scale; x++) {
      const at = (y * width + x) * channels;
      if (want.every((value, i) => data[at + i] === value)) hits++;
    }
  }
  return hits;
}

/** A label cut at 20 characters, with an ellipsis. */
export async function expectCutAt20ch(el: UiLocator, tenDigits: UiLocator): Promise<void> {
  await expect(el).toHaveCSS('text-overflow', 'ellipsis');
  const width = async (of: UiLocator) => (await of.boundingBox())?.width ?? Number.NaN;
  // `ch` is a digit's width: ten digits drawn in the same type are half the cut.
  expect(Math.abs((await width(el)) - 2 * (await width(tenDigits)))).toBeLessThanOrEqual(2);
}

/** Whether `row` is drawn at the comfortable row height, its minimum. */
export async function expectAtRowHeight(row: UiLocator): Promise<void> {
  const min = Number.parseFloat(token('--kira-row-height'));
  const height = (await row.boundingBox())?.height ?? Number.NaN;
  expect(Math.round(height)).toBe(Math.round(min));
}
