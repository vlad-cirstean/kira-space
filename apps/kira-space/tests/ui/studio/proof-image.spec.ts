import {
  expect,
  type Relaunch,
  scroll,
  studioTest as test,
  type UiPage,
  webEval,
} from '../fixtures';
import { IPC } from '../support/ipcChannels';
import { imageControl, openProofWindow, pngHeight, shotFolder } from './support/proof';

// UI half of the proof-image scenario; Go half proofflow TestProofImage supplies every answer.

const TITLES = [
  '#1 Login form, JPEG',
  '#2 Login form, PNG',
  '#3 Login logo, SVG',
  '#4 Long login page',
];
const FORMATS: { mime: string; size: [number, number] }[] = [
  { mime: 'image/jpeg', size: [64, 48] },
  { mime: 'image/png', size: [8, 8] },
  { mime: 'image/svg+xml', size: [40, 30] },
];
const tab = (page: UiPage, n: number) =>
  page.locator('[data-testid="tab"]', { hasText: TITLES[n - 1] });
const region = (page: UiPage) => page.locator('[data-testid="proof-image"]');
const stepReady = (page: UiPage) =>
  expect(page.locator('[data-testid="proof-step"][data-ready="true"]').first()).toBeVisible({
    timeout: 20_000,
  });

// biome-ignore lint/suspicious/noExplicitAny: logged bridge args
type Json = Record<string, any>;

async function openImages(relaunch: Relaunch, url: string): Promise<UiPage> {
  const { window: page } = await relaunch({ control: imageControl() });
  await openProofWindow(page, url);
  await stepReady(page);
  return page;
}

/** Shows each format's step in turn and runs `check` on it. */
async function eachFormat(
  page: UiPage,
  check: (name: string, want: (typeof FORMATS)[number]) => Promise<void>,
): Promise<void> {
  for (const [at, want] of FORMATS.entries()) {
    await tab(page, at + 1).click();
    await expect(region(page)).toBeVisible();
    await check(TITLES[at]?.replace(/^#\d+ /, '') ?? '', want);
    await stepReady(page);
  }
}

type Box = { x: number; y: number; width: number; height: number };
const within = (i: Box, r: Box) =>
  i.x >= r.x - 1 &&
  i.y >= r.y - 1 &&
  i.x + i.width <= r.x + r.width + 1 &&
  i.y + i.height <= r.y + r.height + 1;

test('each stored format decodes and is drawn under its description @desktop', async ({
  relaunch,
  uiServer,
}) => {
  const page = await openImages(relaunch, uiServer.url);
  await eachFormat(page, async (name, want) => {
    await expect(region(page)).toHaveAttribute('aria-label', new RegExp(name));
    const img = region(page).locator('[data-testid="proof-picture"]');
    await expect(img).toHaveAttribute('aria-label', name);
    await expect(img).toHaveAttribute('data-format', want.mime);
    // An SVG is rasterised at a multiple of its size, so the pixels keep the ratio only.
    const pixels = async () => [
      Number(await img.getAttribute('data-natural-width')),
      Number(await img.getAttribute('data-natural-height')),
    ];
    const [w, h] = await pixels();
    const scale = (w ?? 0) / want.size[0];
    expect(want.mime === 'image/svg+xml' ? [1, 2] : [1]).toContain(scale);
    expect(h).toBe(want.size[1] * scale);
    const box = await img.boundingBox();
    expect([box?.width, box?.height]).toEqual(want.size);
  });
});

test('a tall picture stays inside the window at its full height @desktop', async ({
  relaunch,
  uiServer,
}) => {
  const page = await openImages(relaunch, uiServer.url);
  await tab(page, 4).click();
  const img = region(page).locator('[data-testid="proof-picture"]');
  await expect(img).toHaveAttribute('data-natural-height', '2000');
  await stepReady(page);

  const expectFits = async () => {
    await expect
      .poll(async () => {
        const r = await region(page).boundingBox();
        const i = await img.boundingBox();
        if (!r || !i) return false;
        return within(i, r) && Math.abs(i.height - r.height) <= 1 && i.width <= 64;
      })
      .toBe(true);
  };
  await expectFits();
  await page.setViewportSize({ width: 900, height: 500 });
  await expectFits();
});

test('contract: an image step draws each stored format', { tag: '@web' }, async ({
  relaunch,
  uiServer,
}) => {
  const page = await openImages(relaunch, uiServer.url);
  await eachFormat(page, async (name, want) => {
    const img = region(page).getByRole('img');
    await expect(img).toHaveAttribute('alt', name);
    expect(await img.getAttribute('src')).toContain(`data:${want.mime};base64,`);
    await expect
      .poll(() => webEval(img, (el: HTMLImageElement) => [el.naturalWidth, el.naturalHeight]))
      .toEqual(want.size);
  });
});

test('contract: an image step fits the window', { tag: '@web' }, async ({ relaunch, uiServer }) => {
  const page = await openImages(relaunch, uiServer.url);
  await tab(page, 4).click();
  const img = region(page).getByRole('img');
  await expect.poll(() => webEval(img, (el: HTMLImageElement) => el.naturalHeight)).toBe(2000);
  await stepReady(page);

  const expectFits = async () => {
    await expect
      .poll(() =>
        scroll(region(page))
          .read()
          .then((s) => [s.height - s.clientHeight, s.width - s.clientWidth]),
      )
      .toEqual([0, 0]);
    await expect
      .poll(async () => {
        const r = await region(page).boundingBox();
        const i = await img.boundingBox();
        if (!r || !i) return false;
        const inside = within(i, r);
        const fillsHeight = Math.abs(i.height - r.height) <= 1;
        const aspect = Math.abs(i.width - (64 * i.height) / 2000) <= 1;
        return inside && fillsHeight && aspect;
      })
      .toBe(true);
  };
  await expectFits();

  const before = (await img.boundingBox())?.height ?? 0;
  await page.setViewportSize({ width: 900, height: 520 });
  await expect.poll(async () => (await img.boundingBox())?.height ?? before).toBeLessThan(before);
  await expectFits();

  await tab(page, 2).click();
  await expect
    .poll(async () => {
      const i = await region(page).getByRole('img').boundingBox();
      return i ? [Math.round(i.width), Math.round(i.height)] : null;
    })
    .toEqual([8, 8]);
});

test('contract: saving writes a PNG of the image step', { tag: '@web' }, async ({
  relaunch,
  uiServer,
}) => {
  test.setTimeout(180_000);
  const { window: page, control } = await relaunch({
    control: imageControl([{ channel: IPC.proofOpenShotFolder, response: shotFolder() }]),
  });
  await openProofWindow(page, uiServer.url);
  await stepReady(page);
  await expect
    .poll(() =>
      webEval(
        region(page).getByRole('img'),
        (el: HTMLImageElement) => el.complete && el.naturalWidth,
      ),
    )
    .toBe(64);

  await page.locator('[data-testid="proof-shot"]').click();
  await expect
    .poll(() => control.log().filter((c) => c.channel === IPC.proofSavePngTo).length, {
      timeout: 60_000,
    })
    .toBeGreaterThanOrEqual(1);
  const args = control.log().find((c) => c.channel === IPC.proofSavePngTo)?.args as Json;
  expect(args.filename).toMatch(/^01-Login-form/);
  expect(args.pngBase64.startsWith('iVBORw0KGgo')).toBe(true);
  expect(pngHeight(args.pngBase64)).toBeGreaterThan(0);
});

// The step's ready state stands for the decoded picture.
test('contract: an image step saves a PNG @desktop', async ({ relaunch, uiServer }) => {
  const { window: page, control } = await relaunch({
    control: imageControl([{ channel: IPC.proofOpenShotFolder, response: shotFolder() }]),
  });
  await openProofWindow(page, uiServer.url);
  await stepReady(page);
  await expect(region(page)).toBeVisible();

  await page.locator('[data-testid="proof-shot"]').click();
  await expect
    .poll(() => control.log().filter((c) => c.channel === IPC.proofSavePngTo).length, {
      timeout: 60_000,
    })
    .toBeGreaterThanOrEqual(1);
  const args = control.log().find((c) => c.channel === IPC.proofSavePngTo)?.args as Json;
  expect(args.filename).toMatch(/^01-Login-form/);
  expect(args.pngBase64.startsWith('iVBORw0KGgo')).toBe(true);
  expect(pngHeight(args.pngBase64)).toBeGreaterThan(0);
});
