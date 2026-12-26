import { readFileSync } from 'node:fs';
import { otherDriver } from '@workbench/testing/ui/driver/web';
import type { ControlSnapshot } from '../ipc/support/types';
import {
  ACME,
  DB_PATH,
  ORDERS_PATH,
  SCHEMA_PATH,
  SUMMARY,
} from '../screenshots/studio/support/acme';
import { apiTest, expect, part, studioTest, style, test, type UiPage, webEval } from './fixtures';
import { openHttpMode, openHttpModeAndNewRequest } from './studio/support/apiMode';
import { connectFirst } from './studio/support/connect';
import { gutterCell } from './studio/support/grid';
import { openSettings } from './studio/support/settings';
import { expandRow, findRow } from './studio/support/tree';
import { bandOfTask, openPlan } from './support/adeV2';
import { IPC } from './support/ipcChannels';
import { decodePng } from './support/png';
import { pixelRatio, tokenRgb } from './support/twoDrivers';

const SELECT = 'rgb(54, 54, 60)';
const HOVER = 'rgb(39, 39, 44)';
const TEXT = 'rgb(69, 69, 77)';
const ON = 'rgb(51, 51, 58)';
const ON_EDGE = 'rgb(196, 196, 204)';
const MARK = 'rgb(244, 244, 245)';
const OFF_EDGE = 'rgb(62, 62, 69)';
const KNOB = 'rgb(107, 107, 115)';
const FOCUS = 'rgb(161, 161, 170)';
const FIELD = 'rgb(39, 39, 44)';
const FG = 'rgb(212, 212, 216)';

const head = (id: string) =>
  `[data-testid="ade-card"][data-task-id="${id}"] [data-testid="ade-card-head"]`;

test('a selected plan card holds its hover band inside a same-width fg edge, hover is lighter than idle', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch);
  await page.locator(head('T_search')).click();
  await expect(page.locator('[data-testid="ade-card"][data-task-id="T_search"]')).toHaveAttribute(
    'aria-current',
    'true',
  );
  await page.mouse.move(5, 5);
  const selected = page.locator(head('T_search'));
  await expect(selected).toHaveCSS('background-color', bandOfTask('T_search').hover);
  const box = page.locator('[data-testid="ade-card"][data-task-id="T_search"]');
  await expect(box).toHaveCSS('border-top-width', '1px');
  await expect(box).toHaveCSS('border-top-color', FG);
  const other = page.locator(head('T_auth'));
  await expect(other).toHaveCSS('background-color', bandOfTask('T_auth').rest);
  await other.hover();
  await expect(other).toHaveCSS('background-color', bandOfTask('T_auth').hover);
});

test('text selection is the grey --kira-select-text', { tag: '@web' }, async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  const color = await webEval(
    page,
    () => getComputedStyle(document.body, '::selection').backgroundColor,
  );
  expect(color).toBe(TEXT);
  // GPUI draws no CSS outline, so only a browser can grow one on a selected card.
  await page.locator(head('T_search')).click();
  const box = page.locator('[data-testid="ade-card"][data-task-id="T_search"]');
  await expect(box).toHaveAttribute('aria-current', 'true');
  await expect(box).toHaveCSS('outline-style', 'none');
});

const CONTROL: ControlSnapshot[] = [
  { channel: IPC.connectionsList, response: [SUMMARY] },
  ...ACME.control,
];

async function openGrid(page: UiPage): Promise<void> {
  await connectFirst(page);
  await expandRow(page, '');
  await expandRow(page, DB_PATH);
  await expandRow(page, SCHEMA_PATH);
  await (await findRow(page, ORDERS_PATH)).dblclick();
  await expect(page.locator('[data-testid="grid-row"]').first()).toBeVisible({ timeout: 15_000 });
}

studioTest(
  'grid cell and row selection paint grey, a hovered row stays lighter',
  async ({ relaunch }) => {
    const { window: page } = await relaunch({ control: CONTROL, stream: ACME.port });
    await openGrid(page);
    const rows = page.locator('[data-testid="grid-row"]');
    await rows.nth(2).locator('[data-testid="grid-cell"]').nth(2).click();
    await page.mouse.move(5, 5);
    await expect(page.locator(part('grid-cell-selected')).first()).toHaveCSS(
      'background-color',
      SELECT,
    );

    await gutterCell(page, 4).click();
    await page.mouse.move(5, 5);
    const cells = page.locator('[data-testid="grid-row"][data-row="4"] [data-testid="grid-cell"]');
    const n = await cells.count();
    for (let i = 0; i < n; i++) await expect(cells.nth(i)).toHaveCSS('background-color', SELECT);
    await rows.nth(6).hover();
    await expect(rows.nth(6).locator('[data-testid="grid-cell"]').first()).toHaveCSS(
      'background-color',
      HOVER,
    );
  },
);

studioTest(
  'checked switches and checkboxes fill dark grey with a light edge and bright mark',
  async ({ relaunch }) => {
    const { window: page } = await relaunch({
      control: [{ channel: IPC.connectionsList, response: [] }],
    });
    await openSettings(page);
    const on = page
      .locator(
        '[data-slot="dialog-content"] [data-slot="switch"][aria-checked="true"], [data-slot="dialog-content"] [data-slot="checkbox"][aria-checked="true"]',
      )
      .first();
    await expect(on).toBeVisible();
    await expect(on).toHaveCSS('background-color', ON);
    await expect(on).toHaveCSS('border-top-color', ON_EDGE);
    const mark = on.locator('[data-slot="switch-thumb"], [data-slot="checkbox-indicator"]').first();
    const thumb = (await mark.getAttribute('data-slot')) === 'switch-thumb';
    const color = await style(mark, thumb ? 'background-color' : 'color');
    expect(color).toBe(MARK);
  },
);

// The environment radio's tooltip trigger overwrites its `data-state`; the fill must key on
// aria-checked.
test('environment radios: checked is dark filled with a light edge and bright dot, unchecked has a dim edge', async ({
  relaunch,
}) => {
  const env = (id: string, name: string, sortOrder: number, isActive: boolean) => ({
    id,
    name,
    sortOrder,
    isActive,
    color: 'none',
    description: '',
    file: `${name.toLowerCase()}.environment.yaml`,
  });
  const { window: page } = await relaunch({
    control: [
      { channel: IPC.connectionsList, response: [] },
      { channel: IPC.collectionsList, response: { collections: [], items: [] } },
      {
        channel: IPC.variablesListEnvironments,
        response: [env('e1', 'Staging', 0, true), env('e2', 'Production', 1, false)],
      },
      { channel: IPC.apiConfigView, response: { files: [], secrets: [] } },
    ],
  });
  await openHttpMode(page);
  await page.click('[data-testid="api-environments"]');
  const checked = page.locator('[data-testid="matrix-activate-e1"]');
  await expect(checked).toHaveAttribute('aria-checked', 'true');
  await expect(checked).toHaveCSS('background-color', ON);
  await expect(checked).toHaveCSS('border-top-color', ON_EDGE);
  await expect(checked.locator('[data-slot="radio-group-indicator"] > *')).toHaveCSS(
    'background-color',
    MARK,
  );
  const unchecked = page.locator('[data-testid="matrix-activate-e2"]');
  await expect(unchecked).toHaveAttribute('aria-checked', 'false');
  await expect(unchecked).toHaveCSS('background-color', FIELD);
  await expect(unchecked).toHaveCSS('border-top-color', OFF_EDGE);
});

test('an unchecked switch keeps a dim edge and grey knob on the field fill', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({
    control: [{ channel: IPC.connectionsList, response: [] }],
  });
  await openSettings(page);
  await page.click('[data-testid="settings-section-Advanced"]');
  const off = page
    .locator('[data-testid="settings-dialog"] [data-slot="switch"][aria-checked="false"]:visible')
    .first();
  await expect(off).toBeVisible();
  await expect(off).toHaveCSS('background-color', FIELD);
  await expect(off).toHaveCSS('border-top-color', OFF_EDGE);
  await expect(off.locator('[data-slot="switch-thumb"]')).toHaveCSS('background-color', KNOB);
});

test('a keyboard-focused checked switch rings 2px outside its edge', async ({ relaunch }) => {
  const { window: page } = await relaunch({
    control: [{ channel: IPC.connectionsList, response: [] }],
  });
  await openSettings(page);
  await page.click('[data-testid="settings-section-Advanced"]');
  const on = page
    .locator('[data-testid="settings-dialog"] [data-slot="switch"][aria-checked="true"]:visible')
    .first();
  await expect(on).toBeVisible();
  await on.focus();
  await page.keyboard.press('Shift+Tab');
  await page.keyboard.press('Tab');
  await expect(on).toBeFocused();
  if (otherDriver(page)) {
    // GPUI draws no outline: the ring is its own box, 2px of gap and 1px of line out.
    const ring = on.locator('[data-testid="switch-ring"]');
    await expect(ring).toHaveCSS('border-top-color', FOCUS);
    const [inner, outer] = [await on.boundingBox(), await ring.boundingBox()];
    if (!inner || !outer) throw new Error('no switch box');
    expect(inner.x - outer.x).toBe(3);
    expect(outer.width - inner.width).toBe(6);
    return;
  }
  await expect(on).toHaveCSS('outline-style', 'solid');
  await expect(on).toHaveCSS('outline-offset', '2px');
  await expect(on).toHaveCSS('outline-color', FOCUS);
});

// GPUI has no `::selection` rule to read: the drawn picture holds the colour.
apiTest(
  'selected field text is drawn on the grey --kira-select-text @desktop',
  async ({ relaunch }) => {
    const { window: page } = await relaunch({ control: [], pixels: true });
    await openHttpModeAndNewRequest(page);
    const url = page.locator('[data-testid="http-url"]');
    await url.fill('https://example.com/selected');
    await url.focus();
    await page.keyboard.press('ControlOrMeta+a');
    const box = await url.boundingBox();
    if (!box) throw new Error('no url field');
    const path = test.info().outputPath('selection.png');
    await otherDriver(page)?.screenshot(path);
    const { data, width, channels } = decodePng(readFileSync(path));
    const scale = await pixelRatio(page);
    const want = tokenRgb('--kira-select-text').match(/\d+/g)!.map(Number);
    let hits = 0;
    for (let y = Math.round(box.y * scale); y < (box.y + box.height) * scale; y++) {
      for (let x = Math.round(box.x * scale); x < (box.x + box.width) * scale; x++) {
        const at = (y * width + x) * channels;
        if (want.every((value, i) => data[at + i] === value)) hits++;
      }
    }
    // The band behind a line of text, not a stray antialiased edge.
    expect(hits).toBeGreaterThan(500);
  },
);
