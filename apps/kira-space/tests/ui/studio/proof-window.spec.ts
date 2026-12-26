import {
  expect,
  part,
  type Relaunch,
  scroll,
  settle,
  style,
  studioTest as test,
  type UiLocator,
  type UiPage,
  webEval,
} from '../fixtures';
import { contract } from '../support/contract';
import { IPC } from '../support/ipcChannels';
import { selectedText } from '../support/selection';
import { pixelRatio } from '../support/twoDrivers';
import { installClipboardSpy } from './support/clipboard';
import { editorText } from './support/editorText';
import { stepListByKeys } from './support/menu';
import {
  bigTable,
  diffClipboardImage,
  explainedControl,
  LONG_QUERY,
  openProofWindow,
  pngHeight,
  proofControl,
  RESULT_VIEWPORT,
  SESSION_ID,
  session,
  shotFolder,
  shotLocation,
  stepSnapshot,
  threeSteps,
  viewState,
} from './support/proof';

// A capture clones thousands of styled nodes; headless WebKit takes seconds per tab.
const CAPTURE_MS = 60_000;

const copiedImageCount = (page: UiPage) =>
  webEval(
    page,
    () => (window as unknown as { __clipboardImages: Blob[] }).__clipboardImages.length,
  );

const tabTitles = (page: UiPage) =>
  page.locator('[data-testid="proof-tabs"] [data-testid="tab"]').allInnerTexts();
const stepsReady = (page: UiPage) =>
  expect(page.locator('[data-testid="proof-step"][data-ready="true"]').first()).toBeVisible({
    timeout: 20_000,
  });
const setViewStates = (log: { channel: string; args: unknown }[]) =>
  log.filter((c) => c.channel === IPC.proofSetViewState).map((c) => c.args as Json);

// biome-ignore lint/suspicious/noExplicitAny: logged bridge args
type Json = Record<string, any>;

const locationControl = () =>
  proofControl([
    ...threeSteps(),
    { channel: IPC.proofShotLocation, response: shotLocation() },
    {
      channel: IPC.proofChooseShotLocation,
      response: { canceled: false, location: shotLocation(true) },
    },
    { channel: IPC.proofResetShotLocation, response: shotLocation() },
  ]);

async function scrollResultAndLeave(relaunch: Relaunch, url: string) {
  const { window: page, control: log } = await relaunch({
    control: proofControl([
      stepSnapshot(SESSION_ID, 1, 1, 'table', { data: bigTable(160, 20), query: LONG_QUERY }),
      stepSnapshot(SESSION_ID, 1, 2, 'document'),
    ]),
  });
  await openProofWindow(page, url);
  await stepsReady(page);

  const viewport = page.locator(RESULT_VIEWPORT);
  // Inside (0, 800]: a seed taken before the restore write reads this jump as a fling.
  await scroll(viewport).to({ top: 400 });
  await expect.poll(() => setViewStates(log.log()).at(-1)?.state.resultScrollTop).toBe(400);
  await page.locator('[data-testid="tab"]', { hasText: '#2 Doc hit' }).click();
  await expect(page.locator('[data-testid="console-result-doc-row"]').first()).toBeVisible();
  return { page, viewport };
}

async function returnToResult(page: UiPage, viewport: UiLocator): Promise<void> {
  await page.locator('[data-testid="tab"]', { hasText: '#1 Orders before' }).click();
  await expect
    .poll(() =>
      scroll(viewport)
        .read()
        .then((s) => s.top),
    )
    .toBe(400);
}

async function expectRowsDrawn(page: UiPage): Promise<void> {
  const rows = page.locator('[data-testid="proof-step-result"] [data-testid="console-result-row"]');
  await expect
    .poll(async () => Number(await rows.last().getAttribute('data-row')))
    .toBeGreaterThan(5);
}

async function openLocationWindow(relaunch: Relaunch, url: string) {
  const { window: page, control } = await relaunch({ control: locationControl() });
  await openProofWindow(page, url);
  await stepsReady(page);
  const more = page.locator('[data-testid="proof-shot-more"]');
  const location = page.locator('[data-testid="proof-shot-location"]');
  return { page, control, more, location };
}

async function pickLocation(
  page: UiPage,
  control: { log(): { channel: string }[] },
  item: 'choose' | 'reset',
  channel: string,
): Promise<void> {
  await page.locator(`[data-testid="proof-shot-location-${item}"]`).click();
  await expect.poll(() => control.log().filter((c) => c.channel === channel)).toHaveLength(1);
}

async function openDocValue(relaunch: Relaunch, url: string) {
  const { window: page } = await relaunch({ control: proofControl(threeSteps()) });
  await openProofWindow(page, url);
  await stepsReady(page);
  await page.locator('[data-testid="tab"]', { hasText: '#2 Doc hit' }).click();
  const value = page
    .locator('[data-testid="proof-step-result"] [data-testid="document-tree-value"]')
    .first();
  return { page, value };
}

test('the explanation and summary show in full at the larger size', async ({
  relaunch,
  uiServer,
}) => {
  const { window: page } = await relaunch({ control: explainedControl() });
  await openProofWindow(page, uiServer.url);
  await stepsReady(page);

  const detail = contract('proof-explained', 'ProofService.Session') as unknown as {
    summary: string;
    current: { steps: { description: string }[] };
  };
  const summary = page.locator('[data-testid="proof-summary"]');
  const description = page.locator('[data-testid="proof-step-description"]');
  await expect(summary).toHaveText(detail.summary);
  await expect(description).toHaveText(detail.current.steps[0]?.description ?? '');

  const clipped = {
    fits: await scroll(description)
      .read()
      .then((s) => s.width <= s.clientWidth),
    overflow: await style(description, 'text-overflow'),
  };
  expect(clipped.fits).toBe(true);
  expect(clipped.overflow).not.toBe('ellipsis');

  const size = (loc: typeof description) => style(loc, 'font-size').then(Number.parseFloat);
  expect(await size(description)).toBeGreaterThan(
    await size(page.locator('[data-testid="proof-title"]')),
  );
});

test('tabs follow step order and the data renders literally', async ({ relaunch, uiServer }) => {
  const { window: page } = await relaunch({ control: proofControl(threeSteps()) });
  await openProofWindow(page, uiServer.url);
  await stepsReady(page);

  const titles = await tabTitles(page);
  expect(titles.map((t) => t.trim())).toEqual(['#1 Orders before', '#2 Doc hit', '#3 Stats']);
  await expect(page.locator('[data-testid="proof-summary"]')).toHaveCount(0);

  const result = page.locator('[data-testid="proof-step-result"]');
  await expect(
    result.locator('[data-testid="console-result-cell"]', { hasText: '<b>bold</b>' }),
  ).toBeVisible();
  await expect(result.locator(`${part('rich-bold')}`)).toHaveCount(0);
  expect(await editorText(page.locator('[data-testid="proof-step-query"]'))).toBe(
    'select id, name, tags from orders',
  );

  await page.locator('[data-testid="tab"]', { hasText: '#2 Doc hit' }).click();
  await expect(result.locator('[data-testid="console-result-doc-row"]')).toHaveCount(2);
  await page.locator('[data-testid="tab"]', { hasText: '#3 Stats' }).click();
  await expect(result.locator('[data-testid="console-result-kv-row"]')).toHaveCount(2);
});

test('documents and their nested fields open expanded', async ({ relaunch, uiServer }) => {
  // The contract masks both ids to one value, which would share one expansion state.
  const documents = [
    { id: 'd1', body: { a: { nested: true }, z: 1 } },
    { id: 'd2', body: { title: 'Second' } },
  ];
  const { window: page } = await relaunch({
    control: proofControl([
      stepSnapshot(SESSION_ID, 1, 1, 'table'),
      stepSnapshot(SESSION_ID, 1, 2, 'document', { data: { documents } }),
      stepSnapshot(SESSION_ID, 1, 3, 'keyvalue'),
    ]),
  });
  await openProofWindow(page, uiServer.url);
  await stepsReady(page);
  await page.locator('[data-testid="tab"]', { hasText: '#2 Doc hit' }).click();
  const result = page.locator('[data-testid="proof-step-result"]');
  await expect(result.locator('[data-testid="document-body"]')).toHaveCount(2);
  await expect(
    result.locator('[data-testid="document-tree-value"]', { hasText: /^true$/ }).first(),
  ).toBeVisible();

  await result.locator('[data-testid="document-toggle-expand"]').first().click();
  await expect(result.locator('[data-testid="document-body"]')).toHaveCount(1);
  await page.locator('[data-testid="tab"]', { hasText: '#1 Orders before' }).click();
  await page.locator('[data-testid="tab"]', { hasText: '#2 Doc hit' }).click();
  await expect(result.locator('[data-testid="document-body"]')).toHaveCount(2);
});

test('a long key-value value shows in full', async ({ relaunch, uiServer }) => {
  const longValue = Array.from({ length: 60 }, (_, i) => `word${i}`).join(' ');
  const { window: page } = await relaunch({
    control: proofControl([
      stepSnapshot(SESSION_ID, 1, 1, 'table'),
      stepSnapshot(SESSION_ID, 1, 2, 'document'),
      stepSnapshot(SESSION_ID, 1, 3, 'keyvalue', {
        data: {
          entries: [
            { field: 'k', value: longValue },
            { field: 'short', value: 'ok' },
          ],
        },
      }),
    ]),
  });
  await openProofWindow(page, uiServer.url);
  await stepsReady(page);
  await page.locator('[data-testid="tab"]', { hasText: '#3 Stats' }).click();
  const rows = page.locator('[data-testid="console-result-kv-row"]');
  await expect(rows).toHaveCount(2);
  const first = rows
    .first()
    .locator(`${part('record-cell')}`)
    .nth(1);
  await expect(first).toContainText('word59');
  const fit = await scroll(first)
    .read()
    .then((s) => s.height <= s.clientHeight + 1);
  expect(fit).toBe(true);
  const heights = await Promise.all(
    (await rows.all()).map(async (row) => (await row.boundingBox())?.height),
  );
  expect(heights[0]).toBeGreaterThan(heights[1] ?? 0);

  await stepListByKeys(page, rows);
});

test('proof header and step text select @desktop', async ({ relaunch, uiServer }) => {
  const { window: page } = await relaunch({ control: explainedControl() });
  await openProofWindow(page, uiServer.url);
  await stepsReady(page);
  for (const id of ['proof-summary', 'proof-step-description']) {
    const target = page.locator(`[data-testid="${id}"]`);
    const text = ((await target.textContent()) ?? '').trim();
    await target.click({ clickCount: 3 });
    await expect.poll(() => selectedText(page)).toContain(text);
  }
});

test('proof text selects', { tag: '@web' }, async ({ relaunch, uiServer }) => {
  const { window: page } = await relaunch({ control: explainedControl() });
  await openProofWindow(page, uiServer.url);
  await stepsReady(page);
  const selectionOf = () => webEval(page, () => window.getSelection()?.toString() ?? '');
  for (const id of ['proof-summary', 'proof-step-description']) {
    const target = page.locator(`[data-testid="${id}"]`);
    await target.click({ clickCount: 3 });
    expect(await selectionOf()).toContain(((await target.textContent()) ?? '').trim());
  }
});

test('proof document text selects', { tag: '@web' }, async ({ relaunch, uiServer }) => {
  const { page, value } = await openDocValue(relaunch, uiServer.url);
  await value.click({ clickCount: 3 });
  const text = ((await value.textContent()) ?? '').trim();
  expect(await webEval(page, () => window.getSelection()?.toString() ?? '')).toContain(text);
});

test('proof document values select @desktop', async ({ relaunch, uiServer }) => {
  const { page, value } = await openDocValue(relaunch, uiServer.url);
  const text = ((await value.textContent()) ?? '').trim();
  await value.click({ clickCount: 3 });
  await expect.poll(() => selectedText(page)).toContain(text);
});

test('the header shows the proof folder; open, reveal and delete reach the backend', async ({
  relaunch,
  uiServer,
}) => {
  const { window: page, control } = await relaunch({
    control: [...proofControl(), ...threeSteps()],
  });
  await openProofWindow(page, uiServer.url);
  await stepsReady(page);

  await expect(page.locator('[data-testid="proof-path"]')).toHaveText('proofs/checkout-fix');
  await expect(page.locator('[data-testid="proof-left"]')).toHaveCount(0);
  await expect(page.locator('[data-testid="proof-history"]')).toHaveCount(0);

  await page.locator('[data-testid="proof-folder-open"]').click();
  await page.locator('[data-testid="proof-folder-reveal"]').click();
  await expect
    .poll(() =>
      control
        .log()
        .filter((c) => c.channel === IPC.proofOpenFolder || c.channel === IPC.proofRevealFolder)
        .map((c) => [c.channel, c.args]),
    )
    .toEqual([
      [IPC.proofOpenFolder, { sessionId: SESSION_ID }],
      [IPC.proofRevealFolder, { sessionId: SESSION_ID }],
    ]);

  await page.locator('[data-testid="proof-delete"]').click();
  await expect(page.locator('[data-testid="confirm-dialog-message"]')).toContainText(
    'Checkout fix',
  );
  await page.locator('[data-testid="confirm-dialog-confirm"]').click();
  await expect
    .poll(() =>
      control
        .log()
        .filter((c) => c.channel === IPC.proofDelete)
        .map((c) => c.args),
    )
    .toEqual([{ sessionId: SESSION_ID }]);
});

test('a failed delete shows the message without its code', async ({ relaunch, uiServer }) => {
  const { window: page } = await relaunch({
    control: [
      { channel: IPC.proofDelete, error: { code: 'E_IO', message: 'the folder is busy' } },
      ...proofControl(),
      ...threeSteps(),
    ],
  });
  await openProofWindow(page, uiServer.url);
  await stepsReady(page);
  await page.locator('[data-testid="proof-delete"]').click();
  await page.locator('[data-testid="confirm-dialog-confirm"]').click();
  const dialog = page.locator('[data-testid="confirm-dialog-error"]');
  await expect(dialog).toContainText('the folder is busy');
  await expect(dialog).not.toContainText('E_IO');
});

test('scroll and the highlighted cell persist per tab and across a reload', async ({
  relaunch,
  uiServer,
}) => {
  const control = () =>
    proofControl([
      stepSnapshot(SESSION_ID, 1, 1, 'table', { data: bigTable(160, 20), query: LONG_QUERY }),
      stepSnapshot(SESSION_ID, 1, 2, 'document'),
    ]);
  const { window: page, control: log } = await relaunch({ control: control() });
  await openProofWindow(page, uiServer.url);
  await stepsReady(page);

  const viewport = page.locator(RESULT_VIEWPORT);
  // Left is small enough that the clicked column_2 stays visible without scrolling it.
  await scroll(viewport).to({ top: 1200, left: 100 });
  const rows = page.locator('[data-testid="proof-step-result"] [data-testid="console-result-row"]');
  await expect
    .poll(async () => Number(await rows.first().getAttribute('data-row')))
    .toBeGreaterThan(10);
  const cell = page
    .locator('[data-testid="proof-step-result"] [data-testid="console-result-row"][data-row="48"]')
    .locator('[data-testid="console-result-cell"][data-column="column_2"]');
  const selectedText = await cell.innerText();
  await cell.click();
  await page.locator('[data-testid="proof-step-query"]').hover();
  await page.mouse.wheel(0, 300);
  const firstQueryLine = (win: UiPage = page) =>
    win
      .locator(`[data-testid="proof-step-query"] ${part('editor-line')}`)
      .first()
      .innerText();
  await expect.poll(() => firstQueryLine()).not.toMatch(/line_1,?$/);
  const scrolledQueryLine = await firstQueryLine();

  await expect
    .poll(() => {
      const last = setViewStates(log.log()).at(-1)?.state;
      return (
        last &&
        last.selection?.kind === 'cell' &&
        last.resultScrollTop > 0 &&
        last.queryScrollTop > 0
      );
    })
    .toBeTruthy();
  const saved = setViewStates(log.log()).at(-1) as Json;
  expect(saved).toMatchObject({ sessionId: SESSION_ID, rev: 1, ordinal: 1 });
  expect(saved.state.resultScrollLeft).toBeGreaterThan(0);

  const expectRestored = async (win: UiPage) => {
    await stepsReady(win);
    const viewport = win.locator(RESULT_VIEWPORT);
    await expect
      .poll(() =>
        scroll(viewport)
          .read()
          .then((s) => s.top),
      )
      .toBeGreaterThan(1000);
    expect(
      await scroll(viewport)
        .read()
        .then((s) => s.left),
    ).toBeGreaterThan(50);
    const picked = win.locator(`[data-testid="proof-step-result"] ${part('grid-cell-selected')}`);
    await expect(picked).toHaveCount(1);
    await expect(picked).toHaveText(selectedText);
    await expect.poll(() => firstQueryLine(win)).toBe(scrolledQueryLine);
  };

  await page.locator('[data-testid="tab"]', { hasText: '#2 Doc hit' }).click();
  await expect(page.locator('[data-testid="console-result-doc-row"]').first()).toBeVisible();
  await page.locator('[data-testid="tab"]', { hasText: '#1 Orders before' }).click();
  await expectRestored(page);

  const { window: reloaded } = await relaunch({
    control: [
      ...control(),
      { channel: IPC.proofViewState, response: [{ ordinal: 1, state: saved.state }] },
    ],
  });
  await openProofWindow(reloaded, uiServer.url);
  await expectRestored(reloaded);
});

// The fling half is the web list's velocity runway; the GPUI grid has none.
test('a restored result scroll returns with its rows drawn @desktop', async ({
  relaunch,
  uiServer,
}) => {
  const { page, viewport } = await scrollResultAndLeave(relaunch, uiServer.url);
  await returnToResult(page, viewport);
  await expectRowsDrawn(page);
});

test('a restored result scroll renders at rest, not as a fling', { tag: '@web' }, async ({
  relaunch,
  uiServer,
}) => {
  const { page, viewport } = await scrollResultAndLeave(relaunch, uiServer.url);
  await webEval(page, () => window.__kiraScrollTrace?.start());
  await returnToResult(page, viewport);
  await settle(page, 'the scroll trace records the frames after the restore', 300);
  const result = await webEval(page, () => window.__kiraScrollTrace?.stop());
  expect(result).not.toBeNull();
  // No gesture happened: any runway velocity is the restore jump.
  expect(result?.summary.runwayVelocity.max).toBe(0);

  await expectRowsDrawn(page);
});

test('the copied screenshot matches the screen, scroll and highlight included', {
  tag: '@web',
}, async ({ relaunch, uiServer }) => {
  const { window: page } = await relaunch({
    control: proofControl([
      stepSnapshot(SESSION_ID, 1, 1, 'table', { data: bigTable(), query: LONG_QUERY }),
      {
        channel: IPC.proofViewState,
        response: [
          viewState(1, {
            queryScrollTop: 160,
            resultScrollTop: 900,
            resultScrollLeft: 220,
            selection: { kind: 'cell', row: 40, col: 3 },
          }),
        ],
      },
    ]),
  });
  await openProofWindow(page, uiServer.url);
  await stepsReady(page);
  await expect(
    page.locator(`[data-testid="proof-step-result"] ${part('grid-cell-selected')}`),
  ).toHaveCount(1);
  await installClipboardSpy(page, { image: true });

  await page.locator('[data-testid="proof-shot-more"]').click();
  await page.locator('[data-testid="proof-shot-copy"]').click();

  await expect.poll(() => copiedImageCount(page), { timeout: CAPTURE_MS }).toBe(1);

  await page.mouse.move(0, 0);
  const shot = await page.locator('[data-testid="proof-centre"]').screenshot();
  const diff = await diffClipboardImage(page, shot);
  expect(diff.width).toBeGreaterThan(800);
  expect(diff.over).toBeLessThan(0.02);
  expect(diff.mean).toBeLessThan(6);
});

const savedFiles = (log: { channel: string; args: unknown }[]) =>
  log.filter((c) => c.channel === IPC.proofSavePngTo).map((c) => c.args as Json);

test('the copied screenshot includes an open cell editor', { tag: '@web' }, async ({
  relaunch,
  uiServer,
}) => {
  const { window: page } = await relaunch({ control: proofControl(threeSteps()) });
  await openProofWindow(page, uiServer.url);
  await stepsReady(page);
  await page
    .locator('[data-testid="proof-step-result"] [data-testid="console-result-row"][data-row="0"]')
    .locator('[data-testid="console-result-cell"][data-column="name"]')
    .click();
  await expect(page.locator('[data-testid="cell-editor"]')).toBeVisible();
  await installClipboardSpy(page, { image: true });

  await page.locator('[data-testid="proof-shot-more"]').click();
  await page.locator('[data-testid="proof-shot-copy"]').click();
  await expect.poll(() => copiedImageCount(page), { timeout: CAPTURE_MS }).toBe(1);

  await page.mouse.move(0, 0);
  const shot = await page.locator('[data-testid="proof-centre"]').screenshot();
  const diff = await diffClipboardImage(page, shot);
  expect(diff.over).toBeLessThan(0.02);
  expect(diff.mean).toBeLessThan(6);
});

test('save screenshots writes every tab into a new Desktop folder with no picker', async ({
  relaunch,
  uiServer,
}) => {
  test.setTimeout(180_000);
  const { window: page, control } = await relaunch({
    control: proofControl([
      ...threeSteps(),
      { channel: IPC.proofOpenShotFolder, response: shotFolder() },
    ]),
  });
  await openProofWindow(page, uiServer.url);
  await stepsReady(page);

  // Measured before the save: the status strip it raises shrinks the panes.
  const centre = await page.locator('[data-testid="proof-centre"]').boundingBox();
  await page.locator('[data-testid="proof-shot"]').click();
  await expect.poll(() => savedFiles(control.log()).length, { timeout: CAPTURE_MS }).toBe(3);

  const files = savedFiles(control.log());
  expect(files.map((f) => f.filename)).toEqual([
    '01-Orders-before.png',
    '02-Doc-hit.png',
    '03-Stats.png',
  ]);
  const dpr = await pixelRatio(page);
  for (const f of files) {
    expect(f.folderId).toBe('shot_test');
    expect(f.pngBase64.startsWith('iVBORw0KGgo')).toBe(true);
    expect(Math.abs(pngHeight(f.pngBase64) - (centre?.height ?? 0) * dpr)).toBeLessThanOrEqual(3);
  }
  await expect
    .poll(() => control.log().filter((c) => c.channel === IPC.proofCloseShotFolder).length)
    .toBe(1);
  expect(control.log().filter((c) => c.channel === IPC.proofChooseShotLocation)).toHaveLength(0);
  await expect(
    page.locator('[data-testid="proof-tabs"] [data-testid="tab"][data-active="true"]'),
  ).toContainText('#1');

  const status = page.locator('[data-testid="proof-shot-status"]');
  await expect(status).toContainText(String(shotFolder().path));
  await page.locator('[data-testid="proof-shot-reveal"]').click();
  await expect
    .poll(() => control.log().filter((c) => c.channel === IPC.proofRevealShotFolder))
    .toHaveLength(1);
  expect(
    control.log().find((c) => c.channel === IPC.proofRevealShotFolder)?.args as Json,
  ).toMatchObject({ folderId: 'shot_test' });
});

test('the menu shows and changes where screenshots go @desktop', async ({ relaunch, uiServer }) => {
  const { page, control, more, location } = await openLocationWindow(relaunch, uiServer.url);
  // The block keeps the path's case, and does not overprint the item below it.
  const expectLocation = async (path: string): Promise<void> => {
    await expect(location).toContainText(path);
    const block = await location.boundingBox();
    const choose = await page.locator('[data-testid="proof-shot-location-choose"]').boundingBox();
    expect(block?.height ?? 0).toBeGreaterThan(30);
    expect((block?.y ?? 0) + (block?.height ?? 0)).toBeLessThanOrEqual(choose?.y ?? 0);
  };
  await more.click();
  await expectLocation(String(shotLocation().path));
  await expect(location).toContainText('Default');
  await expect(page.locator('[data-testid="proof-shot-location-reset"]')).toHaveCount(0);

  await pickLocation(page, control, 'choose', IPC.proofChooseShotLocation);
  await more.click();
  await expectLocation(String(shotLocation(true).path));
  await pickLocation(page, control, 'reset', IPC.proofResetShotLocation);
});

test('the menu shows and changes the save location', { tag: '@web' }, async ({
  relaunch,
  uiServer,
}) => {
  const { page, control, more, location } = await openLocationWindow(relaunch, uiServer.url);
  // Block must not clip, uppercase, or overprint the item below it.
  const expectLocationLayout = async (): Promise<void> => {
    const layout = await webEval(location, (el) => {
      const choose = document.querySelector('[data-testid="proof-shot-location-choose"]');
      return {
        clipped: el.scrollHeight > el.clientHeight + 1,
        transform: getComputedStyle(el).textTransform,
        bottom: el.getBoundingClientRect().bottom,
        chooseTop: choose?.getBoundingClientRect().top ?? 0,
      };
    });
    expect(layout.clipped).toBe(false);
    expect(layout.transform).toBe('none');
    expect(layout.bottom).toBeLessThanOrEqual(layout.chooseTop);
  };
  await more.click();
  await expect(location).toContainText(String(shotLocation().path));
  await expectLocationLayout();
  await expect(location).toContainText('Default');
  await expect(page.locator('[data-testid="proof-shot-location-reset"]')).toHaveCount(0);

  await pickLocation(page, control, 'choose', IPC.proofChooseShotLocation);
  await more.click();
  await expect(location).toContainText(String(shotLocation(true).path));
  await expectLocationLayout();
  await pickLocation(page, control, 'reset', IPC.proofResetShotLocation);
});

test('a missing location shows the error and saves nothing', async ({ relaunch, uiServer }) => {
  const message = 'The save location /Users/test/Gone no longer exists.';
  const { window: page, control } = await relaunch({
    control: proofControl([
      ...threeSteps(),
      {
        channel: IPC.proofOpenShotFolder,
        error: { code: 'E_BAD_REQUEST', message },
      },
    ]),
  });
  await openProofWindow(page, uiServer.url);
  await stepsReady(page);

  await page.locator('[data-testid="proof-shot"]').click();
  const status = page.locator('[data-testid="proof-shot-status"]');
  await expect(status).toContainText(message);
  await expect(status).toHaveAttribute('data-tone', 'error');
  expect(savedFiles(control.log())).toHaveLength(0);
  await page.locator('[data-testid="proof-shot-status-dismiss"]').click();
  await expect(status).toHaveCount(0);
});

test('saving does not wait on a step that failed to load', async ({ relaunch, uiServer }) => {
  test.setTimeout(180_000);
  const { window: page, control } = await relaunch({
    control: proofControl([
      stepSnapshot(SESSION_ID, 1, 1, 'table'),
      {
        channel: IPC.proofStep,
        args: { sessionId: SESSION_ID, rev: 1, ordinal: 2 },
        error: { code: 'E_INTERNAL', message: 'step unreadable' },
      },
      stepSnapshot(SESSION_ID, 1, 3, 'keyvalue'),
      { channel: IPC.proofOpenShotFolder, response: shotFolder() },
    ]),
  });
  await openProofWindow(page, uiServer.url);
  await stepsReady(page);

  const started = Date.now();
  await page.locator('[data-testid="proof-shot"]').click();
  await expect.poll(() => savedFiles(control.log()).length, { timeout: CAPTURE_MS }).toBe(3);
  // The ready timeout is 15 s; a failed step must not burn it.
  expect(Date.now() - started).toBeLessThan(14_000);
});

test('the cell editor shows a clicked cell read-only', async ({ relaunch, uiServer }) => {
  const { window: page } = await relaunch({ control: proofControl(threeSteps()) });
  await openProofWindow(page, uiServer.url);
  await stepsReady(page);

  const key = await page.locator('[data-testid="proof-step"]').getAttribute('data-step-key');
  const dock = page.locator(`[data-testid="cell-editor"][data-tab-id="${key}"]`);
  await expect(dock).toHaveCount(0);

  const cell = page
    .locator('[data-testid="proof-step-result"] [data-testid="console-result-row"][data-row="0"]')
    .locator('[data-testid="console-result-cell"][data-column="name"]');
  await cell.click();
  await expect(dock).toBeVisible();
  await expect(dock.locator('[data-testid="cell-editor-panel"]')).toHaveAttribute(
    'data-read-only',
    'true',
  );
  await expect
    .poll(() => editorText(dock.locator('[data-testid="cell-editor-encoded"]')))
    .toBe('alpha');

  await page.locator('[data-testid="tab"]', { hasText: '#2 Doc hit' }).click();
  await expect(page.locator('[data-testid="console-result-doc-row"]').first()).toBeVisible();
  await expect(page.locator('[data-testid="cell-editor"]')).toHaveCount(0);
  await page.locator('[data-testid="tab"]', { hasText: '#1 Orders before' }).click();
  await expect(dock).toBeVisible();

  await page.locator('[data-testid="tab"]', { hasText: '#3 Stats' }).click();
  await page
    .locator('[data-testid="proof-step-result"] [data-testid="console-result-kv-row"]')
    .first()
    .click();
  const kvDock = page.locator('[data-testid="cell-editor"]');
  await expect(kvDock).toBeVisible();
  await expect(kvDock.locator('[data-testid="cell-editor-panel"]')).toHaveAttribute(
    'data-read-only',
    'true',
  );
});

test('an agent edit is the current revision: no change panel, no compare, no pending badge', async ({
  relaunch,
  uiServer,
}) => {
  const detail = session();
  const { window: page } = await relaunch({
    control: proofControl(
      ['keep', 'replaced', 'brand new'].map((d, i) =>
        stepSnapshot(SESSION_ID, detail.current.rev, i + 1, 'keyvalue', { description: d }),
      ),
    ),
  });
  await openProofWindow(page, uiServer.url);
  await stepsReady(page);
  await expect(page.locator('[data-testid="proof-change"]')).toHaveCount(0);
  await expect(page.locator('[data-testid="proof-right"]')).toHaveCount(0);
  await expect(page.locator('[data-testid="proof-view-compare"]')).toHaveCount(0);
  await expect(page.locator('[data-testid="proof-pending"]')).toHaveCount(0);
  await expect(page.locator('[data-testid="proof-accept"]')).toHaveCount(0);
  await expect(page.locator('[data-testid="proof-reject"]')).toHaveCount(0);
});
