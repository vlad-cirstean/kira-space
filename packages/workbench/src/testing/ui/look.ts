/** A named state of a named region, for the two look checks. A `visual` run takes the picture of
 * `toHaveScreenshot`. With `KIRA_LOOK=<dir>` either driver writes what it drew as
 * `<dir>/<web|gpui>/<state>.json`, which `specs/look/compare.ts` pairs; `KIRA_LOOK_PICTURES=1` adds
 * a PNG of the whole window beside it. */
import { appendFile, mkdir, writeFile } from 'node:fs/promises';
import { basename, join } from 'node:path';
import {
  expect,
  type Locator,
  type Page,
  type PageAssertionsToHaveScreenshotOptions,
  test,
} from '@playwright/test';
import { installCaptureFonts } from '../screenshots/capture.ts';
import type { MarkNode } from './driver/host.ts';
import { lookParts } from './driver/parts.ts';
import type { UiLocator, UiPage } from './driver/surface';
import { otherDriver, type UiDriverOps } from './driver/web.ts';
import { type WebTree, webTree } from './lookTree.ts';

export const LOOK_DIR = process.env.KIRA_LOOK;
export const LOOK_PICTURES = Boolean(LOOK_DIR && process.env.KIRA_LOOK_PICTURES);

export type LookOptions = PageAssertionsToHaveScreenshotOptions & {
  /** `false` for a state no committed picture covers. */
  picture?: false;
};

/** The fonts `kira-testhost` shapes with. */
export const lookFonts = (page: Page): Promise<void> => installCaptureFonts(page, { force: true });

/** Ends what fades or slides in; a spinner, which never ends, stands at its start. */
const stillAnimations = (page: Page): Promise<void> =>
  page.evaluate(() => {
    for (const animation of document.getAnimations()) {
      if (animation.effect?.getComputedTiming().endTime === Number.POSITIVE_INFINITY)
        animation.cancel();
      else animation.finish();
    }
  });

async function settled(region: Locator): Promise<WebTree & { unsettled?: true }> {
  const read = async () => {
    await stillAnimations(region.page());
    return webTree(region, lookParts());
  };
  await region.page().evaluate(() => document.fonts.ready);
  let tree = await read();
  for (let i = 0; i < 20; i++) {
    await region.page().waitForTimeout(100);
    const next = await read();
    const same = JSON.stringify(next) === JSON.stringify(tree);
    tree = next;
    if (same) return tree;
  }
  return { ...tree, unsettled: true };
}

/** Marks what `toHaveScreenshot` would paint over, so the compare leaves it out as well. */
const setMasked = async (mask: readonly Locator[], on: boolean): Promise<void> => {
  for (const locator of mask)
    await locator.evaluateAll((elements, add) => {
      for (const element of elements) element.toggleAttribute('data-look-mask', add);
    }, on);
};

function blank(node: MarkNode, masked: ReadonlySet<number>): MarkNode {
  if (masked.has(node.n)) return { ...node, masked: true, children: [] };
  const children = node.children?.map((child) => ('n' in child ? blank(child, masked) : child));
  return { ...node, children };
}

/** The marks `mask` names on GPUI. A selector with no meaning there, a browser's own scrollbar,
 * names none. */
async function maskedMarks(driver: UiDriverOps, mask: readonly UiLocator[]): Promise<Set<number>> {
  const found = new Set<number>();
  for (const locator of mask) {
    const count = await locator.count().catch((error: Error) => {
      if (error.message.includes('no meaning on GPUI marks')) return 0;
      throw error;
    });
    for (let i = 0; i < count; i++) found.add((await driver.markTree(locator.nth(i))).n);
  }
  return found;
}

function stateOf(name: string): string {
  const spec = basename(test.info().file, '.spec.ts');
  return `${spec}--${name.replace(/\.png$/, '')}`;
}

async function write(
  side: 'web' | 'gpui',
  state: string,
  dump: { base?: string; tree: MarkNode; unnamed?: string[]; unsettled?: true },
): Promise<string> {
  const dir = join(LOOK_DIR as string, side);
  await mkdir(dir, { recursive: true });
  await writeFile(join(dir, `${state}.json`), JSON.stringify({ state, ...dump }));
  return join(dir, `${state}.png`);
}

export async function look(
  target: UiPage | UiLocator,
  name: string,
  options: LookOptions = {},
): Promise<void> {
  const { picture, ...shot } = options;
  const page = 'mouse' in target ? target : target.page();
  const region = 'mouse' in target ? null : target;
  const driver = otherDriver(page);
  if (!driver) {
    const web = page as Page;
    if (!LOOK_DIR) {
      if (picture !== false) await expect(target as Page).toHaveScreenshot(name, shot);
      return;
    }
    if (region) await (region as Locator).waitFor();
    const mask = shot.mask ?? [];
    await setMasked(mask, true);
    const dump = await settled((region as Locator | null) ?? web.locator('body'));
    await setMasked(mask, false);
    const png = await write('web', stateOf(name), dump);
    if (LOOK_PICTURES)
      await web.screenshot({ path: png, animations: 'disabled', caret: 'hide', mask });
    return;
  }
  if (!LOOK_DIR) return;
  if (region) {
    // As the web's element screenshot, which scrolls a target below the fold into view.
    await region.scrollIntoViewIfNeeded();
    await region.waitFor();
  }
  const masked = await maskedMarks(driver, (shot.mask ?? []) as unknown as UiLocator[]);
  const tree = await driver.markTree(region);
  const base = region ? tree.under : tree.background;
  const png = await write('gpui', stateOf(name), { base, tree: blank(tree, masked) });
  if (LOOK_PICTURES) await driver.screenshot(png);
  if (process.env.KIRA_LOOK_IDLE) await countIdleDraws(page as UiPage, driver, stateOf(name));
}

/** `KIRA_LOOK_IDLE=1`: what the state left alone still draws in ten seconds, a line per state in
 * `<dir>/idle.jsonl`. It moves the app's clock, so a test's later steps may fail. */
async function countIdleDraws(page: UiPage, driver: UiDriverOps, state: string): Promise<void> {
  // The first wait lets what the screen started finish.
  await driver.settle(page, 'idle', 2000);
  const before = await driver.draws();
  await driver.settle(page, 'idle', 10_000);
  const draws = (await driver.draws()) - before;
  await appendFile(join(LOOK_DIR as string, 'idle.jsonl'), `${JSON.stringify({ state, draws })}\n`);
}
