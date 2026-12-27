import type { Browser } from '@playwright/test';
import { SCALE } from './capture.ts';

export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

const SHADOW = '0 1px 2px rgb(0 0 0 / 0.12), 0 8px 24px rgb(0 0 0 / 0.16)';
/** The corner of a menu, popover or dialog (`--radius`). */
const RADIUS = 8;

/** An element's picture on a transparent canvas, with a shadow. */
export async function floating(
  browser: Browser,
  raw: Buffer,
  box: Rect,
  padding: number,
): Promise<Buffer> {
  const width = Math.ceil(box.width);
  const height = Math.ceil(box.height);
  const viewport = { width: width + padding * 2, height: height + padding * 2 };
  const context = await browser.newContext({ viewport, deviceScaleFactor: SCALE });
  const shot = await context.newPage();
  try {
    await shot.setContent(`<!doctype html>
<html><body style="margin:0;background:transparent">
<div id="wrap" style="box-sizing:border-box;width:${viewport.width}px;height:${viewport.height}px;padding:${padding}px">
<img id="raw" style="display:block;width:${width}px;height:${height}px;border-radius:${RADIUS}px;box-shadow:${SHADOW}" src="data:image/png;base64,${raw.toString('base64')}">
</div></body></html>`);
    await shot.evaluate(() => Promise.all([...document.images].map((img) => img.decode())));
    return await shot.locator('#wrap').screenshot({ omitBackground: true, animations: 'disabled' });
  } finally {
    await context.close();
  }
}
