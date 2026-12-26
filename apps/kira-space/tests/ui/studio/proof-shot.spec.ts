import { readFileSync, writeFileSync } from 'node:fs';
import { otherDriver } from '@workbench/testing/ui/driver/web';
import { expect, studioTest as test } from '../fixtures';
import { IPC } from '../support/ipcChannels';
import { decodePng, type Pixels } from '../support/png';
import {
  bigTable,
  imageControl,
  LONG_QUERY,
  markdownControl,
  openProofWindow,
  proofControl,
  SESSION_ID,
  shotClipboard,
  stepSnapshot,
  threeSteps,
  viewState,
} from './support/proof';

// The native window draws a screenshot from the step's data, not from what it painted, so the two
// are held together here. The web clones its own DOM and has its own case.

const CAPTURE_MS = 60_000;
/** A pixel counts as different past this on any channel. */
const FAR = 48;

// biome-ignore lint/suspicious/noExplicitAny: logged bridge args
type Json = Record<string, any>;

function crop(
  from: Pixels,
  box: { x: number; y: number; width: number; height: number },
  scale: number,
): Pixels {
  const [x, y] = [Math.round(box.x * scale), Math.round(box.y * scale)];
  const [width, height] = [Math.round(box.width * scale), Math.round(box.height * scale)];
  const data = Buffer.alloc(width * height * from.channels);
  for (let row = 0; row < height; row++) {
    const start = ((y + row) * from.width + x) * from.channels;
    from.data.copy(data, row * width * from.channels, start, start + width * from.channels);
  }
  return { width, height, channels: from.channels, data };
}

function difference(a: Pixels, b: Pixels): { mean: number; over: number } {
  expect([a.width, a.height]).toEqual([b.width, b.height]);
  const pixels = a.width * a.height;
  let sum = 0;
  let over = 0;
  for (let i = 0; i < pixels; i++) {
    let far = 0;
    for (let k = 0; k < 3; k++) {
      const one = a.data[i * a.channels + k] ?? 0;
      far = Math.max(far, Math.abs(one - (b.data[i * b.channels + k] ?? 0)));
    }
    sum += far;
    if (far > FAR) over++;
  }
  return { mean: sum / pixels, over: over / pixels };
}

const added = (log: { channel: string; args: unknown }[]) =>
  log
    .filter((c) => c.channel === IPC.proofAddShotClip)
    .map((c) => Buffer.from((c.args as Json).pngBase64, 'base64'));

/** `KIRA_SHOT_DIR` keeps both pictures of a case, to look at. */
function keep(name: string, drawn: Buffer, screen: Buffer): void {
  const dir = process.env.KIRA_SHOT_DIR;
  if (!dir) return;
  writeFileSync(`${dir}/${name}-drawn.png`, drawn);
  writeFileSync(`${dir}/${name}-screen.png`, screen);
}

const CASES = [
  {
    name: 'a scrolled table with a chosen cell and its editor',
    steps: [stepSnapshot(SESSION_ID, 1, 1, 'table', { data: bigTable(), query: LONG_QUERY })],
    views: [viewState(1, { queryScrollTop: 160, resultScrollTop: 900, resultScrollLeft: 220 })],
    click: '[data-testid="console-result-cell"][data-column="column_3"]',
  },
  { name: 'a table', steps: threeSteps().slice(0, 1), views: [], click: null },
  {
    name: 'documents',
    steps: [stepSnapshot(SESSION_ID, 1, 1, 'document')],
    views: [],
    click: null,
  },
  {
    name: 'key values',
    steps: [stepSnapshot(SESSION_ID, 1, 1, 'keyvalue')],
    views: [],
    click: null,
  },
  { name: 'a picture', control: imageControl(), views: [], click: null },
  { name: 'markdown', control: markdownControl(), views: [], click: null },
];

for (const shown of CASES) {
  test(
    `the drawn screenshot matches the pane: ${shown.name}`,
    { tag: '@desktop' },
    async ({ relaunch, uiServer }, testInfo) => {
      test.setTimeout(180_000);
      const { window: page, control } = await relaunch({
        pixels: true,
        control: [
          ...(shown.control ?? proofControl(shown.steps)),
          { channel: IPC.proofViewState, response: shown.views },
          ...shotClipboard(),
        ],
      });
      await openProofWindow(page, uiServer.url);
      await expect(page.locator('[data-testid="proof-step"][data-ready="true"]')).toBeVisible({
        timeout: 20_000,
      });
      if (shown.click) {
        await page.locator(`[data-testid="proof-step-result"] ${shown.click}`).first().click();
        await expect(page.locator('[data-testid="cell-editor"]')).toBeVisible();
      }
      await page.mouse.move(0, 0);
      const whole = testInfo.outputPath('window.png');
      await otherDriver(page)?.screenshot(whole);
      const box = await page.locator('[data-testid="proof-centre"]').boundingBox();
      if (!box) throw new Error('the pane has no box');

      await page.locator('[data-testid="proof-shot"]').click();
      await expect
        .poll(() => added(control.log()).length, { timeout: CAPTURE_MS })
        .toBeGreaterThan(0);
      const [drawn] = added(control.log()) as [Buffer];
      keep(shown.name.replaceAll(' ', '-'), drawn, readFileSync(whole));

      const a = decodePng(drawn);
      const screen = decodePng(readFileSync(whole));
      const scale = a.width / box.width;
      expect(a.height).toBe(Math.round(box.height * scale));
      const b = crop(screen, box, scale);
      const diff = difference(a, b);
      if (process.env.KIRA_SHOT_DIR)
        process.stdout.write(`${shown.name}: ${JSON.stringify(diff)}\n`);
      // The editor's scrollbars are the one thing not drawn.
      expect(diff.over).toBeLessThan(shown.click ? 0.014 : 0.004);
      expect(diff.mean).toBeLessThan(shown.click ? 2.2 : 1.2);
    },
  );
}
