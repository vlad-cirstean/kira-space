/** A named state of a named region, for the two look checks. A `visual` run takes the picture of
 * `toHaveScreenshot`. With `KIRA_LOOK=<dir>` either driver writes what it drew as
 * `<dir>/<web|gpui>/<state>.json`, which `specs/look/compare.ts` pairs; `KIRA_LOOK_PICTURES=1` adds
 * a PNG of the whole window beside it. */
import { mkdir, writeFile } from 'node:fs/promises';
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
import { otherDriver } from './driver/web.ts';
import { type WebTree, webTree } from './lookTree.ts';

export const LOOK_DIR = process.env.KIRA_LOOK;
export const LOOK_PICTURES = Boolean(LOOK_DIR && process.env.KIRA_LOOK_PICTURES);

export type LookOptions = PageAssertionsToHaveScreenshotOptions & {
  /** `false` for a state no committed picture covers. */
  picture?: false;
};

/** The fonts `kira-testhost` shapes with. The appearance setting writes the data font inline, so
 * the rule must win over it. */
export async function lookFonts(page: Page): Promise<void> {
  await installCaptureFonts(page);
  await page.addInitScript(() => {
    const apply = () => {
      const style = document.createElement('style');
      style.textContent =
        ":root:root:root{--kira-font-ui:'Inter',sans-serif!important;--kira-font-family:'JetBrains Mono',monospace!important}";
      document.head.appendChild(style);
    };
    document.addEventListener('DOMContentLoaded', apply);
  });
}

async function settled(region: Locator): Promise<WebTree> {
  await region.page().evaluate(() => document.fonts.ready);
  let tree = await webTree(region, lookParts());
  // A spinner never rests, so the last read stands after a bounded wait.
  for (let i = 0; i < 20; i++) {
    await region.page().waitForTimeout(100);
    const next = await webTree(region, lookParts());
    const same = JSON.stringify(next) === JSON.stringify(tree);
    tree = next;
    if (same) break;
  }
  return tree;
}

function stateOf(name: string): string {
  const spec = basename(test.info().file, '.spec.ts');
  return `${spec}--${name.replace(/\.png$/, '')}`;
}

async function write(
  side: 'web' | 'gpui',
  state: string,
  dump: { base?: string; tree: MarkNode },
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
    const dump = await settled((region as Locator | null) ?? web.locator('body'));
    const png = await write('web', stateOf(name), dump);
    if (LOOK_PICTURES) await web.screenshot({ path: png, animations: 'disabled', caret: 'hide' });
    return;
  }
  if (!LOOK_DIR) return;
  if (region) await region.waitFor();
  const png = await write('gpui', stateOf(name), { tree: await driver.markTree(region) });
  if (LOOK_PICTURES) await driver.screenshot(png);
}
