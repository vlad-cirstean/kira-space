import { mkdtemp, readFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import type { Page } from '@playwright/test';
import sharp from 'sharp';
import type { UiPage } from '../ui/driver/surface';
import { otherDriver } from '../ui/driver/web.ts';
import { composing, frame, SCALE, saveShot } from './capture.ts';
import { floating, type Rect } from './crop.ts';

// Presentation shots of the app, from the pixels `kira-testhost` renders. Not a test helper:
// nothing here asserts app behaviour.

/** The whole window as a PNG at `SCALE` pixels per CSS px. */
async function picture(page: Page, consoleErrors: readonly string[]): Promise<Buffer> {
  const driver = otherDriver(page as unknown as UiPage);
  if (!driver) throw new Error('app shots run on the GPUI driver (`bun run screenshots`)');
  // Takes the pointer off whatever it last hovered.
  await page.mouse.move(0, 0);
  const dir = await mkdtemp(join(tmpdir(), 'kira-shot-'));
  try {
    const path = join(dir, 'window.png');
    await driver.screenshot(path);
    if (consoleErrors.length > 0) throw new Error(consoleErrors.join('\n'));
    const raw = await readFile(path);
    const size = page.viewportSize();
    const { width } = await sharp(raw).metadata();
    if (!size || width !== size.width * SCALE)
      throw new Error(`the picture is ${width} px wide, want ${SCALE} per CSS px`);
    return raw;
  } finally {
    await rm(dir, { recursive: true, force: true });
  }
}

const cut = (png: Buffer, box: Rect): Promise<Buffer> =>
  sharp(png)
    .extract({
      left: Math.round(box.x * SCALE),
      top: Math.round(box.y * SCALE),
      width: Math.round(box.width * SCALE),
      height: Math.round(box.height * SCALE),
    })
    .png()
    .toBuffer();

export async function captureWindow(
  page: Page,
  id: string,
  consoleErrors: readonly string[],
): Promise<void> {
  const raw = await picture(page, consoleErrors);
  const png = await composing((browser) => frame(browser, raw));
  await saveShot(`framed/${id}`, png, { framed: true });
}

export interface CropOptions {
  readonly id: string;
  /** `floating`: element on a transparent canvas with a shadow. `region`: window clip around the
   * element, real neighbours at the edges. */
  readonly kind: 'floating' | 'region';
  readonly selector: string;
  /** CSS px around the element. Default 24 (`floating`) or 12 (`region`). */
  readonly padding?: number;
  /** `region` only: trim the vertical range to the first `top` match's top and last `bottom`
   * match's bottom. */
  readonly top?: string;
  readonly bottom?: string;
  readonly consoleErrors: readonly string[];
}

async function boxOf(page: Page, selector: string, last = false): Promise<Rect> {
  const matches = page.locator(selector);
  const box = await (last ? matches.last() : matches.first()).boundingBox();
  if (!box) throw new Error(`no box for ${selector}`);
  return box;
}

/** Writes `screenshots/crop/<id>.webp`. Call once the element shows its key content; the
 * caller asserts that. */
export async function captureCrop(page: Page, options: CropOptions): Promise<void> {
  const { id, kind, selector, consoleErrors } = options;
  const target = page.locator(selector).first();
  await target.waitFor();
  // The clip is window-relative: a target scrolled out of view has no height.
  await target.scrollIntoViewIfNeeded();
  const raw = await picture(page, consoleErrors);
  const box = await boxOf(page, selector);
  const size = page.viewportSize();
  if (!size) throw new Error('captureCrop needs a viewport');
  const clip = (b: Rect, padding: number): Rect => {
    const x = Math.max(0, b.x - padding);
    const y = Math.max(0, b.y - padding);
    const right = Math.min(size.width, b.x + b.width + padding);
    const bottom = Math.min(size.height, b.y + b.height + padding);
    return { x, y, width: right - x, height: bottom - y };
  };
  if (kind === 'floating') {
    const shown = clip(box, 0);
    const element = await cut(raw, shown);
    const png = await composing((browser) =>
      floating(browser, element, shown, options.padding ?? 24),
    );
    await saveShot(`crop/${id}`, png);
    return;
  }
  if (options.top) {
    const top = await boxOf(page, options.top);
    box.height += box.y - top.y;
    box.y = top.y;
  }
  if (options.bottom) {
    const bottom = await boxOf(page, options.bottom, true);
    box.height = bottom.y + bottom.height - box.y;
  }
  await saveShot(`crop/${id}`, await cut(raw, clip(box, options.padding ?? 12)));
}
