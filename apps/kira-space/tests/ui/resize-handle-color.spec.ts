import { otherDriver } from '@workbench/testing/ui/driver/web';
import { center, expectDragging, expectIdle, openDock } from '@workbench/testing/ui/panelResize';
import type { ControlSnapshot } from '../ipc/support/types';
import {
  apiTest,
  expect,
  part,
  studioTest,
  style,
  test,
  type UiLocator,
  type UiPage,
  webEval,
} from './fixtures';
import { openHttpModeAndNewRequest } from './studio/support/apiMode';
import { connectAndExpand } from './studio/support/connect';
import { newConnectionControl, postgresCreateArgs } from './studio/support/connectionArgs';
import {
  ORDER_ITEMS_PATH,
  orderItemsFixture,
  postgresConnectionSummary,
} from './studio/support/postgresFixture';
import { findRow } from './studio/support/tree';

// Every pane/column resize bar is neutral grey (--kira-resize*), never blue; idle is --kira-border,
// hover and drag one step up.

const IDLE_LINE = 'rgb(50, 50, 55)';
const HOVER = 'rgb(82, 82, 91)';
const DRAG = 'rgb(142, 142, 151)';
const TRANSPARENT = 'rgba(0, 0, 0, 0)';

function expectNeutral(color: string): void {
  const rgb = color.match(/\d+/g)?.slice(0, 3).map(Number);
  if (!rgb || rgb.length < 3) throw new Error(`unparsable colour ${color}`);
  expect(Math.max(...rgb) - Math.min(...rgb)).toBeLessThanOrEqual(12);
}

const bg = (el: UiLocator) => style(el, 'background-color');
const shadow = (el: UiLocator) => style(el, 'box-shadow');

async function expectHoverAndDrag(
  page: UiPage,
  handle: UiLocator,
  read: (el: UiLocator) => Promise<string>,
  axis: 'x' | 'y',
): Promise<void> {
  // Not `hover()`: a splitter's pointer band may cover its handle.
  const at = await center(handle);
  await page.mouse.move(at.x, at.y);
  await expect.poll(() => read(handle)).toBe(HOVER);
  expectNeutral(await read(handle));
  await page.mouse.down();
  await page.mouse.move(at.x + (axis === 'x' ? 10 : 0), at.y + (axis === 'y' ? -10 : 0), {
    steps: 3,
  });
  await page.mouse.move(at.x, at.y);
  await expectDragging(page, handle);
  await expect.poll(() => read(handle)).toBe(DRAG);
  expectNeutral(await read(handle));
  await page.mouse.up();
}

test('project panel handle: idle transparent, grey hover, grey drag', async ({ relaunch }) => {
  const { window: page } = await relaunch();
  const handle = page.locator('[data-slot="resizable-handle"]').first();
  expect(await bg(handle)).toBe(TRANSPARENT);
  await expectHoverAndDrag(page, handle, bg, 'x');
  await page.mouse.move(5, 5);
  await expectIdle(page, handle);
  await expect.poll(() => bg(handle)).toBe(TRANSPARENT);
});

test('ops dock handle: grey hover, grey drag', async ({ relaunch }) => {
  const { window: page } = await relaunch();
  await openDock(page);
  const handle = page.locator('[role="separator"][aria-label="Resize operations panel"]');
  await expectHoverAndDrag(page, handle, bg, 'y');
});

apiTest('line handle: grey idle divider, grey hover, grey drag', async ({ relaunch }) => {
  const { window: page } = await relaunch();
  await openHttpModeAndNewRequest(page);
  const view = page.locator('[data-testid="http-request-view"]');
  const handle = view.locator('[role="separator"][aria-label="Resize request pane"]');
  // The web's handle draws the idle line itself; GPUI's is the pane's bottom border.
  await expect
    .poll(async () => {
      if (!otherDriver(page)) return shadow(handle);
      const pane = view.locator('[data-testid="request-splitter-pane-0"]');
      return style(pane, 'border-bottom-color');
    })
    .toContain(IDLE_LINE);
  await expectHoverAndDrag(page, handle, bg, 'y');
});

apiTest('monaco sash hover border is grey', { tag: '@web' }, async ({ relaunch }) => {
  const { window: page } = await relaunch();
  await openHttpModeAndNewRequest(page);
  await page.click('[data-testid="http-request-pane-body"]');
  await page.click('[data-testid="http-body-mode-code"]');
  const root = page.locator(`[data-testid="http-request-pane"] ${part('editor')}`).first();
  await expect(root).toBeVisible();
  const value = (await style(root, '--vscode-sash-hoverBorder')).trim().toLowerCase();
  expect(['#52525b', '#52525bff']).toContain(value);
});

// The line is the web handle's `::after`; GPUI marks it inside the handle.
async function lineColour(page: UiPage, handle: UiLocator): Promise<string> {
  return otherDriver(page)
    ? style(handle.locator('[data-testid="grid-resize-line"]'), 'background-color')
    : webEval(handle, (n) => getComputedStyle(n, '::after').backgroundColor);
}

studioTest('slickgrid column handle: grey hover, grey drag', async ({ relaunch }) => {
  const CONNECTION_ID = 'conn-resize-colour';
  const control: ControlSnapshot[] = [
    ...newConnectionControl(
      postgresCreateArgs('Resize Colour DB'),
      postgresConnectionSummary(CONNECTION_ID, 'Resize Colour DB', 'cyan'),
    ),
    ...orderItemsFixture(CONNECTION_ID).control,
  ];
  const { window: page } = await relaunch({
    control,
    stream: orderItemsFixture(CONNECTION_ID).port,
  });
  await connectAndExpand(page, 'Resize Colour DB');
  await (await findRow(page, ORDER_ITEMS_PATH)).dblclick();

  const header = page.locator('[data-testid="grid-header-cell"][data-column="quantity"]');
  await expect(header).toBeVisible();
  const handle = header.locator(part('grid-resize-handle'));
  await expect(handle).toHaveCount(1);
  await handle.hover();
  await expect.poll(() => lineColour(page, handle)).toBe(HOVER);
  const at = await center(handle);
  await page.mouse.down();
  await page.mouse.move(at.x + 30, at.y, { steps: 4 });
  await expect.poll(() => lineColour(page, handle)).toBe(DRAG);
  expectNeutral(await lineColour(page, handle));
  await page.mouse.up();
});
