/** Reads a spec needs on both drivers where only the browser has the property itself. */
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { test } from '@playwright/test';
import type { UiLocator, UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import { onWeb, otherDriver, scroll, style } from '@workbench/testing/ui/driver/web';
import { tagName, webEval, webEvalAll } from '@workbench/testing/ui/webOnly';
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

/** A property only a browser has; `gpui` is what a mark, which cannot hold another value, gives. */
export async function webStyle(
  locator: UiLocator,
  property: string,
  gpui: string,
): Promise<string> {
  let value = gpui;
  await onWeb(locator.page(), async () => {
    value = await style(locator, property);
  });
  return value;
}

/** A day off's drop area draws the diagonal stripes; a workday's does not. */
export async function expectHatch(drop: UiLocator, hatched: boolean): Promise<void> {
  const page = drop.page();
  let web = false;
  await onWeb(page, async () => {
    web = true;
    const image = await style(drop, 'background-image');
    if (!hatched) expect(image).toBe('none');
    else {
      expect(image).toContain('repeating-linear-gradient');
      expect(image).toContain('rgb(50, 50, 55)');
    }
  });
  if (web) return;
  await expect(drop.getByTestId('ade-day-hatch')).toHaveCount(hatched ? 1 : 0);
}

/** How many elements under the plan are drawn as a date gutter: 60px wide, 2px right edge. */
export async function dateGutters(plan: UiLocator): Promise<number> {
  let count: number | undefined;
  await onWeb(plan.page(), async () => {
    // One read: a style read per node outlasts the test timeout.
    count = await webEvalAll(
      plan.locator('*'),
      (els) =>
        els.filter((e) => {
          const cs = getComputedStyle(e);
          return cs.width === '60px' && cs.borderRightWidth === '2px';
        }).length,
    );
  });
  if (count !== undefined) return count;
  let found = 0;
  for (const node of await plan.locator('[data-testid]').all()) {
    const box = await node.boundingBox();
    if (box?.width === 60 && (await style(node, 'border-right-width')) === '2px') found++;
  }
  return found;
}

/** The gap between the first two rows of a key and value list. */
export async function rowGap(list: UiLocator): Promise<string> {
  let gap: string | undefined;
  await onWeb(list.page(), async () => {
    gap = await style(list, 'row-gap');
  });
  if (gap !== undefined) return gap;
  const rows = list.getByTestId('key-value-row');
  const top = await rows.nth(0).boundingBox();
  const next = await rows.nth(1).boundingBox();
  return `${(next?.y ?? 0) - ((top?.y ?? 0) + (top?.height ?? 0))}px`;
}

/** A title held to one line and cut with an ellipsis. */
export async function ellipsisLine(
  title: UiLocator,
): Promise<{ textOverflow: string; oneLine: boolean; cut: boolean }> {
  let line: { textOverflow: string; oneLine: boolean; cut: boolean } | undefined;
  await onWeb(title.page(), async () => {
    const inner = title.locator(':scope > :first-child');
    const { width: scrollWidth, clientWidth } = await scroll(inner).read();
    line = {
      textOverflow: await style(inner, 'text-overflow'),
      oneLine: (await style(inner, 'white-space')) === 'nowrap',
      cut: scrollWidth > clientWidth,
    };
  });
  if (line) return line;
  const textOverflow = await style(title, 'text-overflow');
  const height = (await title.boundingBox())?.height ?? 0;
  return {
    textOverflow,
    oneLine: height === Number.parseFloat(await style(title, 'line-height')),
    cut: textOverflow === 'ellipsis',
  };
}

/** The shared 1px keyboard focus ring: an inner outline on web, the box's own border on GPUI. */
export async function expectFocusRing(el: UiLocator): Promise<void> {
  const ring = tokenRgb('--kira-focus');
  let web = false;
  await onWeb(el.page(), async () => {
    web = true;
    const read = async () => ({
      outlineStyle: await style(el, 'outline-style'),
      outlineWidth: await style(el, 'outline-width'),
      outlineOffset: await style(el, 'outline-offset'),
      outlineColor: await style(el, 'outline-color'),
      boxShadow: await style(el, 'box-shadow'),
    });
    await expect.poll(async () => (await read()).outlineColor).toBe(ring);
    const drawn = await read();
    expect(drawn.outlineStyle).toBe('solid');
    expect(drawn.outlineWidth).toBe('1px');
    expect(drawn.outlineOffset).toBe('-1px');
    expect(drawn.boxShadow).toBe('none');
  });
  if (web) return;
  for (const side of ['top', 'right', 'bottom', 'left']) {
    await expect(el).toHaveCSS(`border-${side}-color`, ring);
    await expect(el).toHaveCSS(`border-${side}-width`, '1px');
  }
}

/** Whether the element matched by `el` holds the keyboard focus now. */
export async function holdsFocus(el: UiLocator): Promise<boolean> {
  let held: boolean | undefined;
  await onWeb(el.page(), async () => {
    held = (await el.and(el.page().locator(':focus')).count()) > 0;
  });
  if (held !== undefined) return held;
  try {
    await expect(el).toBeFocused({ timeout: 1 });
    return true;
  } catch {
    return false;
  }
}

/** The chrome type sizes in px: the web's `--kira-t-*` variables. GPUI has no variables, so it
 * gives them as `tokens.css` derives them from the font size. */
export async function typeScale(page: UiPage): Promise<{ sm: number; md: number; lg: number }> {
  const md = Number.parseFloat(token('--kira-font-size'));
  let sizes = { sm: md - 1, md, lg: md + 1 };
  await onWeb(page, async () => {
    const read = (name: string) =>
      webEval(
        page,
        (n) => {
          // `getComputedStyle` keeps calc() literal in custom properties; a real property
          // reduces it.
          const probe = document.createElement('div');
          probe.style.cssText = `position:absolute;visibility:hidden;width:var(${n})`;
          document.documentElement.appendChild(probe);
          const value = Number.parseFloat(getComputedStyle(probe).width);
          probe.remove();
          return value;
        },
        name,
      );
    sizes = {
      sm: await read('--kira-t-sm'),
      md: await read('--kira-t-md'),
      lg: await read('--kira-t-lg'),
    };
  });
  return sizes;
}

/** The top padding of `el`. A GPUI mark states no padding for a card, so there it is the gap
 * from its top to `first`, the tallest thing on its first line. */
export async function paddingTop(el: UiLocator, first: UiLocator): Promise<number> {
  let px: number | null = null;
  await onWeb(el.page(), async () => {
    px = Number.parseFloat(await style(el, 'padding-top'));
  });
  if (px !== null) return px;
  const [outer, inner] = await Promise.all([el.boundingBox(), first.boundingBox()]);
  if (!outer || !inner) throw new Error('paddingTop: no box');
  return inner.y - outer.y;
}

/** The interface font: what the web's `body` takes; GPUI has no such element and names it Inter. */
export async function interfaceFont(page: UiPage): Promise<string> {
  let family = 'Inter';
  await onWeb(page, async () => {
    family = await style(page.locator('body'), 'font-family');
  });
  return family;
}

/** The colour a `--kira-*` variable resolves to, as a computed style reads it. */
export async function cssColour(page: UiPage, name: string): Promise<string> {
  let colour = tokenRgb(name);
  await onWeb(page, async () => {
    colour = await webEval(
      page,
      (n) => {
        const probe = document.createElement('div');
        probe.style.backgroundColor = `var(${n})`;
        document.body.appendChild(probe);
        const found = getComputedStyle(probe).backgroundColor;
        probe.remove();
        return found;
      },
      name,
    );
  });
  return colour;
}

/** Device pixels per CSS pixel; the headless GPUI window has a scale factor of 2. */
export async function pixelRatio(page: UiPage): Promise<number> {
  let ratio = 2;
  await onWeb(page, async () => {
    ratio = await webEval(page, () => window.devicePixelRatio);
  });
  return ratio;
}

/** Whether a label shows the "on" colour: a class on the web, the drawn text colour on GPUI. */
export async function expectLit(el: UiLocator, lit: boolean): Promise<void> {
  let web = false;
  await onWeb(el.page(), async () => {
    web = true;
    const assertion = expect(el);
    await (lit ? assertion : assertion.not).toHaveClass(/text-state-on/);
  });
  if (web) return;
  const assertion = expect.poll(() => style(el, 'color'));
  await (lit ? assertion : assertion.not).toBe(tokenRgb('--kira-state-on'));
}

/** GPUI: how many pixels of `el`'s box are drawn in exactly the token's colour. */
export async function drawnPixels(page: UiPage, el: UiLocator, name: string): Promise<number> {
  const box = await el.boundingBox();
  if (!box) throw new Error('no box to read pixels from');
  const path = test.info().outputPath(`pixels-${name}.png`);
  await otherDriver(page)?.screenshot(path);
  const { data, width, channels } = decodePng(readFileSync(path));
  const scale = await pixelRatio(page);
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

/** A label cut at 20 characters: a class on the web; both drivers cut it with an ellipsis. */
export async function expectCutAt20ch(el: UiLocator, tenDigits: UiLocator): Promise<void> {
  await onWeb(el.page(), () => expect(el).toHaveClass(/max-w-\[20ch\]/));
  await expect(el).toHaveCSS('text-overflow', 'ellipsis');
  const width = async (of: UiLocator) => (await of.boundingBox())?.width ?? Number.NaN;
  // `ch` is a digit's width: ten digits drawn in the same type are half the cut.
  expect(Math.abs((await width(el)) - 2 * (await width(tenDigits)))).toBeLessThanOrEqual(2);
}

/** A long value in a text box: a browser scrolls it and draws an ellipsis; a GPUI input cuts it at
 * the box, with no ellipsis and no scroll width to read. */
export async function expectCutInput(input: UiLocator): Promise<void> {
  await onWeb(input.page(), async () => {
    const { width, clientWidth } = await scroll(input).read();
    expect(width > clientWidth).toBe(true);
    expect(await style(input, 'text-overflow')).toBe('ellipsis');
  });
}

/** What only a browser names about a button's description: phrasing content, tied to the button. */
export async function expectDescribes(
  button: UiLocator,
  text: UiLocator,
  words: string,
): Promise<void> {
  await onWeb(button.page(), async () => {
    expect(await tagName(text)).toBe('SPAN');
    const describedBy = (await button.getAttribute('aria-describedby')) ?? '';
    await expect(button.page().locator(`#${describedBy}`)).toContainText(words);
  });
}

/** The top bar's layout mode, which only a browser names. */
export async function expectGridBar(bar: UiLocator): Promise<void> {
  await onWeb(bar.page(), () => expect(bar).toHaveCSS('display', 'grid'));
}

/** Whether `row` is drawn at its minimum height. GPUI states no minimum, so there it is the
 * comfortable row height. */
export async function expectAtRowHeight(row: UiLocator): Promise<void> {
  let min = Number.parseFloat(token('--kira-row-height'));
  await onWeb(row.page(), async () => {
    min = Number.parseFloat(await style(row, 'min-height'));
  });
  const height = (await row.boundingBox())?.height ?? Number.NaN;
  expect(Math.round(height)).toBe(Math.round(min));
}
