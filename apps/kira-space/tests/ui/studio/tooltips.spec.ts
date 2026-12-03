import type { Locator, Page } from '@playwright/test';
import type { ControlSnapshot, PortSnapshot } from '../../ipc/support/types';
import { expect, studioTest as test } from '../fixtures';
import {
  installFakeTimers,
  runPastTooltipDelay,
  runToJustBeforeTooltipDelay,
  settleTooltipSkipDelay,
} from '../support/clock';
import { IPC } from '../support/ipcChannels';
import { connectionCreateArgs, createConnection } from './support/connect';
import {
  COMPOSITE_PK_META,
  COMPOSITE_PK_PATH,
  compositePkConnectAndOpen,
  postgresConnectionSummary,
} from './support/postgresFixture';
import { assertTooltipShows, tooltipContent } from './support/tooltip';
import { connectionRow, expandRow, findRow, openRowMenu } from './support/tree';

// Real-captured app.composite_pk fixture, as mutations.spec.ts uses (a PK with no inbound FK; scenario 3 needs the PK checkbox in ColumnsMenu). One continuous session, no relaunch().

const DB_PATH = 'database:kira_test';
const APP_PATH = `${DB_PATH}/schema:app`;

const CONNECTION_ID = 'conn-tooltips';
const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Tooltips DB', 'blue');
const FIXTURE = compositePkConnectAndOpen(CONNECTION_ID);

const RO_CONNECTION_ID = 'conn-tooltips-ro';
const RO_CONNECTION_SUMMARY = {
  ...postgresConnectionSummary(RO_CONNECTION_ID, 'Tooltips DB (RO)', 'red'),
  readOnly: true,
};
const RO_FIXTURE = compositePkConnectAndOpen(RO_CONNECTION_ID);

const RW_CONTROL: ControlSnapshot[] = [
  { channel: IPC.connectionsList, response: [] },
  {
    channel: IPC.connectionsCreate,
    args: connectionCreateArgs('Tooltips DB'),
    response: CONNECTION_SUMMARY,
  },
  ...FIXTURE.control,
];
const RW_PORT: PortSnapshot[] = [...FIXTURE.port];

const CONTROL: ControlSnapshot[] = [
  ...RW_CONTROL,
  {
    channel: IPC.connectionsCreate,
    args: connectionCreateArgs('Tooltips DB (RO)'),
    response: RO_CONNECTION_SUMMARY,
  },
  ...RO_FIXTURE.control,
];

const PORT: PortSnapshot[] = [...RW_PORT, ...RO_FIXTURE.port];

// `tooltipContent`/`assertTooltipShows` live in `./support/tooltip`; the ipc/e2e-real specs share this helper.

/** Scenario 1's connect-and-open steps for the geometry tests: they need a real grid open (`.slick-header-columns` for AttributeTooltip's container prop) but not scenario 2's read-only connection. */
async function openConnectionAndGrid(page: Page): Promise<void> {
  await createConnection(page, 'postgres', 'Tooltips DB');

  const connRow = connectionRow(page);
  await expect(connRow).toBeVisible();
  await openRowMenu(page, '');
  await page.click('[data-testid="menu-item-connect"]');
  await expect(connRow.locator('.status-dot')).toHaveAttribute('data-status', 'connected', {
    timeout: 10_000,
  });
  await expandRow(page, '');
  await expandRow(page, DB_PATH);
  await expandRow(page, APP_PATH);
  await (await findRow(page, COMPOSITE_PK_PATH)).dblclick();
  await expect(page.locator('[data-testid="data-grid"]')).toBeVisible();
}

test('tooltips — app-owned surface: delay, disabled controls, popovers, a11y', async ({
  relaunch,
  consoleErrors,
}) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });

  await openConnectionAndGrid(page);
  const connRow = connectionRow(page);

  await installFakeTimers(page);
  await page.mouse.move(4, 4);
  await settleTooltipSkipDelay(page);
  const refreshButton = page.locator('[data-testid="toolbar-refresh"]');
  await refreshButton.hover();
  await runToJustBeforeTooltipDelay(page);
  await expect(tooltipContent(page)).toHaveCount(0);
  await runPastTooltipDelay(page);
  await expect(tooltipContent(page)).toBeVisible({ timeout: 3_000 });
  await expect(tooltipContent(page)).toContainText('Refresh');

  await page.mouse.move(4, 4);
  await expect(tooltipContent(page)).toHaveCount(0);
  await page.clock.resume();

  // ColumnsMenu's PK checkbox carries a hint only when locked; the checkbox is reka's CheckboxRoot (role="checkbox" on a `<button>`).
  await page.click('[data-testid="toolbar-columns"]');
  await expect(page.locator('[data-testid="columns-menu"]')).toBeVisible();
  const pkCheckbox = page
    .locator('.columns-menu-item.is-pk [data-testid="columns-menu-item"]')
    .first();
  await expect(pkCheckbox).toBeVisible();
  await assertTooltipShows(page, pkCheckbox, /Primary key, always shown/);
  // reka's DismissableLayer dismisses only its highest layer per Escape: with the tooltip above the menu, one Escape closes the tooltip, not both.
  await page.mouse.move(4, 4);
  await expect(tooltipContent(page)).toHaveCount(0);
  await page.keyboard.press('Escape');
  await expect(page.locator('[data-testid="columns-menu"]')).toHaveCount(0);

  // Scenario 2, a disabled control: Blink dispatches no pointer events on a disabled form control, so a naive mouseenter implementation never sees this hover.
  await connRow.locator('[data-testid="tree-twisty"]').click(); // collapse — keeps the two connections' tree paths distinct
  await createConnection(page, 'postgres', 'Tooltips DB (RO)');

  const roConnRow = connectionRow(page, 'Tooltips DB (RO)');
  await expect(roConnRow).toBeVisible();
  await roConnRow.click({ button: 'right' });
  await expect(page.locator('[data-testid="context-menu"]')).toBeVisible();
  await page.click('[data-testid="menu-item-connect"]');
  await expect(roConnRow.locator('.status-dot')).toHaveAttribute('data-status', 'connected', {
    timeout: 10_000,
  });
  await roConnRow.locator('[data-testid="tree-twisty"]').click();
  await expandRow(page, DB_PATH);
  await expandRow(page, APP_PATH);
  await (await findRow(page, COMPOSITE_PK_PATH)).dblclick();
  await expect(page.locator('[data-testid="data-grid"]')).toBeVisible();

  const addRowButton = page.locator('[data-testid="toolbar-add-row"]');
  await expect(addRowButton).toBeDisabled();
  // The disabled `<button>` receives no pointer events in Blink, so the never-disabled wrapper `<span>` is the trigger and hit target.
  await assertTooltipShows(page, addRowButton.locator('xpath=..'), 'Connection is read-only');

  const projectPanel = page.locator('[data-testid="project-panel"]');
  const wasVisible = (await projectPanel.count()) > 0;
  const toggleButton = page.locator('[data-testid="toggle-project-panel"]');
  await assertTooltipShows(page, toggleButton, 'Connections');
  // reka generates the content id itself: assert the trigger's aria-describedby resolves to real, matching content, not a literal string.
  const describedById = await toggleButton.getAttribute('aria-describedby');
  expect(describedById).toBeTruthy();
  await expect(page.locator(`#${describedById}`)).toContainText('Connections');
  await expect(toggleButton).toHaveAttribute('aria-label', 'Connections');

  await toggleButton.click();
  await expect(projectPanel).toHaveCount(wasVisible ? 0 : 1);
  await toggleButton.click(); // restore, so the tree is still usable if anything runs after this
  await expect(projectPanel).toHaveCount(wasVisible ? 1 : 0);

  const tenantIdHeader = page.locator('[data-testid="grid-header-cell"][data-column="tenant_id"]');
  await tenantIdHeader.hover();
  await expect(tooltipContent(page)).toBeVisible({ timeout: 3_000 });
  await expect(tooltipContent(page).locator('[data-testid="tooltip-title"]')).toHaveText(
    'tenant_id',
  );
  await expect(tooltipContent(page).locator('[data-testid="tooltip-meta"]')).not.toBeEmpty();
  await expect(tooltipContent(page).locator('[data-testid="tooltip-body"]')).not.toBeEmpty();
  const meta = (
    await tooltipContent(page).locator('[data-testid="tooltip-meta"]').innerText()
  ).trim();
  const body = (
    await tooltipContent(page).locator('[data-testid="tooltip-body"]').innerText()
  ).trim();
  const tags = await tooltipContent(page).locator('[data-testid="tooltip-tag"]').allInnerTexts();
  expect(tags).toEqual(['PK', 'NOT NULL']);
  await expect(tooltipContent(page).locator('[data-testid="tooltip-note"]')).toHaveCount(0);
  const plain = ['tenant_id', meta, ...tags, body].join('\n');
  await expect(tenantIdHeader).toHaveAttribute('data-kira-tip', plain);
  await expect(tenantIdHeader).toHaveAttribute('aria-label', plain);

  // A hover elsewhere closes it (AttributeTooltip's `leave()`, same rearm window as TooltipProvider's skipDelayDuration).
  await page.mouse.move(4, 4);
  await expect(tooltipContent(page)).toHaveCount(0);

  await page.clock.pauseAt((await page.evaluate(() => Date.now())) + 10_000);
  await settleTooltipSkipDelay(page);
  await refreshButton.hover();
  await runToJustBeforeTooltipDelay(page);
  await runPastTooltipDelay(page);
  await expect(tooltipContent(page)).toContainText('Refresh');
  await expect(tooltipContent(page).locator('[data-testid="tooltip-title"]')).toHaveCount(0);

  expect(consoleErrors).toEqual([]);
});

// A real `.hover()` cannot reach it: both scenarios place it away from the header's natural position to force flip/shift.
async function injectHeaderTooltipTrigger(
  page: Page,
  style: { top?: string; bottom?: string; left?: string; right?: string },
): Promise<Locator> {
  await page.evaluate((s) => {
    const header = document.querySelector('.slick-header-columns');
    if (!header) throw new Error('.slick-header-columns not found — grid not open');
    const rect = header.getBoundingClientRect();
    const px = (v: string | undefined): number | null =>
      v === undefined ? null : Number.parseFloat(v);
    const relative: Record<string, string> = {};
    const top = px(s.top);
    if (top !== null) relative.top = `${top - rect.top}px`;
    const left = px(s.left);
    if (left !== null) relative.left = `${left - rect.left}px`;
    const right = px(s.right);
    if (right !== null) relative.right = `${right - (window.innerWidth - rect.right)}px`;
    const bottom = px(s.bottom);
    if (bottom !== null) relative.bottom = `${bottom - (window.innerHeight - rect.bottom)}px`;
    const btn = document.createElement('button');
    btn.id = 'g20-tooltip-trigger';
    btn.textContent = 'x';
    btn.setAttribute('data-kira-tip', 'Geometry test tooltip');
    Object.assign(btn.style, {
      position: 'fixed',
      width: '20px',
      height: '20px',
      ...relative,
    });
    header.appendChild(btn);
  }, style);
  return page.locator('#g20-tooltip-trigger');
}

async function hoverInjectedTrigger(trigger: Locator): Promise<void> {
  await trigger.evaluate((el) => {
    const rect = el.getBoundingClientRect();
    el.dispatchEvent(
      new PointerEvent('pointermove', {
        bubbles: true,
        clientX: rect.x + rect.width / 2,
        clientY: rect.y + rect.height / 2,
      }),
    );
  });
}

test('tooltips — flips below the trigger when there is no room above', async ({
  relaunch,
  consoleErrors,
}) => {
  const { window: page } = await relaunch({ control: RW_CONTROL, stream: RW_PORT });
  await openConnectionAndGrid(page);
  await page.setViewportSize({ width: 1000, height: 400 });

  // Almost no room above (4px), plenty below (376px): reka's default `side: "top"` cannot fit, so avoidCollisions must flip it below.
  const trigger = await injectHeaderTooltipTrigger(page, { top: '4px', left: '400px' });
  await hoverInjectedTrigger(trigger);
  const tip = tooltipContent(page);
  await expect(tip).toBeVisible({ timeout: 3_000 });
  const tipBox = await tip.boundingBox();
  const triggerBox = await trigger.boundingBox();
  if (!tipBox || !triggerBox) throw new Error('tooltip or trigger has no box');

  expect(
    tipBox.y,
    'flip: the tooltip renders below the trigger, not merely clamped on-screen above it',
  ).toBeGreaterThanOrEqual(triggerBox.y + triggerBox.height - 1);
  expect(
    tipBox.y + tipBox.height,
    'the flipped tooltip must itself stay on-screen',
  ).toBeLessThanOrEqual(400 + 1);

  expect(consoleErrors).toEqual([]);
});

test('tooltips — shifts back on-screen near a horizontal viewport edge', async ({
  relaunch,
  consoleErrors,
}) => {
  const { window: page } = await relaunch({ control: RW_CONTROL, stream: RW_PORT });
  await openConnectionAndGrid(page);
  await page.setViewportSize({ width: 400, height: 400 });
  // The injected trigger's offsets read the header's rect: let the resize's layout settle first.
  await page.evaluate(
    () => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))),
  );

  const trigger = await injectHeaderTooltipTrigger(page, { top: '200px', right: '4px' });
  await hoverInjectedTrigger(trigger);
  const tip = tooltipContent(page);
  await expect(tip).toBeVisible({ timeout: 3_000 });
  const viewportWidth = await page.evaluate(() => window.innerWidth);
  // The resize can land after the first paint, so the shifted position settles by polling.
  await expect
    .poll(
      async () => {
        const box = await tip.boundingBox();
        return box ? box.x >= 0 && box.x + box.width <= viewportWidth : false;
      },
      { message: 'shift: the tooltip stays on-screen (both edges)' },
    )
    .toBe(true);

  expect(consoleErrors).toEqual([]);
});

const TENANT_COMMENT =
  'Owning tenant; never reused after a tenant is deleted. Set by the provisioning service.\nSee the tenants table for the full lifecycle.';

test('tooltips — column header separates explanation from comment', async ({
  relaunch,
  consoleErrors,
}) => {
  const meta = {
    ...COMPOSITE_PK_META,
    columns: COMPOSITE_PK_META.columns.map((c) =>
      c.name === 'tenant_id' ? { ...c, comment: TENANT_COMMENT } : c,
    ),
  };
  const control = RW_CONTROL.map((c) =>
    c.channel === IPC.treeDescribe ? { ...c, response: { meta, source: 'server' } } : c,
  );
  const { window: page } = await relaunch({ control, stream: RW_PORT });
  await openConnectionAndGrid(page);

  const tip = tooltipContent(page);
  const part = (id: string): Locator => tip.locator(`[data-testid="${id}"]`);
  const tenantIdHeader = page.locator('[data-testid="grid-header-cell"][data-column="tenant_id"]');
  await tenantIdHeader.hover();
  await expect(tip).toBeVisible({ timeout: 3_000 });

  await expect(part('tooltip-title')).toHaveText('tenant_id');
  await expect(part('tooltip-meta')).toHaveText('integer');
  expect(await part('tooltip-tag').allInnerTexts()).toEqual(['PK', 'NOT NULL']);
  const body = (await part('tooltip-body').innerText()).trim();
  expect(body).not.toBe('');
  expect(body).not.toContain('Owning tenant');
  await expect(part('tooltip-note-label')).toHaveText('Comment');
  expect(await part('tooltip-note-text').innerText()).toBe(TENANT_COMMENT);

  const box = async (id: string) => {
    const b = await part(id).boundingBox();
    if (!b) throw new Error(`${id} has no box`);
    return b;
  };
  const [header, tagsBox, bodyBox, noteBox, tipBox] = [
    await box('tooltip-header'),
    await box('tooltip-tags'),
    await box('tooltip-body'),
    await box('tooltip-note'),
    await tip.boundingBox(),
  ];
  if (!tipBox) throw new Error('tooltip has no box');
  expect(header.y + header.height).toBeLessThanOrEqual(tagsBox.y + 1);
  expect(tagsBox.y + tagsBox.height).toBeLessThanOrEqual(bodyBox.y + 1);
  expect(bodyBox.y + bodyBox.height).toBeLessThanOrEqual(noteBox.y + 1);
  expect(tipBox.width).toBeLessThanOrEqual(385);

  const plain = ['tenant_id', 'integer', 'PK', 'NOT NULL', body, 'Comment', TENANT_COMMENT].join(
    '\n',
  );
  await expect(tenantIdHeader).toHaveAttribute('data-kira-tip', plain);
  await expect(tenantIdHeader).toHaveAttribute('aria-label', plain);

  await page.mouse.move(4, 4);
  await expect(tip).toHaveCount(0);

  await page.locator('[data-testid="grid-header-cell"][data-column="name"]').hover();
  await expect(tip).toBeVisible({ timeout: 3_000 });
  await expect(part('tooltip-title')).toHaveText('name');
  expect(await part('tooltip-tag').allInnerTexts()).toEqual(['Nullable']);
  await expect(part('tooltip-note')).toHaveCount(0);

  expect(consoleErrors).toEqual([]);
});
