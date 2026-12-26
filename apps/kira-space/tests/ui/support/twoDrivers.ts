/** Reads a spec needs on both drivers where only the browser has the property itself. */
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import type { UiLocator } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import { onWeb, scroll, style } from '@workbench/testing/ui/driver/web';
import { webEvalAll } from '@workbench/testing/ui/webOnly';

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
