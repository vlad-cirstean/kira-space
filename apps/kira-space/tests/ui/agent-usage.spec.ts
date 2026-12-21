import type { Page } from '@playwright/test';
import { defaultSettings } from '../../frontend/src/state/settingsDomain';
import { expect, test } from './fixtures';
import { FIXED_NOW, openPlan } from './support/adeV2';
import { contract } from './support/contract';
import { IPC } from './support/ipcChannels';
import { emitWailsEvent } from './support/mockRuntime';

// The Claude Code usage limits item in the ADE status bar, and its Settings switch.

const HOUR = 3_600_000;

function snapshot(five: number | null, seven: number | null, extra: Record<string, unknown> = {}) {
  return {
    state: 'ok',
    fiveHour: five === null ? null : { usedPercent: five, resetsAt: FIXED_NOW + 2 * HOUR },
    sevenDay: seven === null ? null : { usedPercent: seven, resetsAt: FIXED_NOW + 50 * HOUR },
    updatedAt: FIXED_NOW - 5 * 60_000,
    ...extra,
  };
}

interface UsageWindow {
  usedPercent: number;
  resetsAt: number;
}

// Backend snapshot (flows/usageflow, contract claude-usage); times are wall-clock, so dates come
// from FIXED_NOW.
function fromContract(key: string) {
  const snap = contract<{
    fiveHour: UsageWindow | null;
    sevenDay: UsageWindow | null;
    state: string;
  }>('agent-usage', key);
  return {
    ...snap,
    fiveHour: snap.fiveHour && { ...snap.fiveHour, resetsAt: FIXED_NOW + 2 * HOUR },
    sevenDay: snap.sevenDay && { ...snap.sevenDay, resetsAt: FIXED_NOW + 50 * HOUR },
    updatedAt: FIXED_NOW - 5 * 60_000,
  };
}

const pct = (w: UsageWindow | null) => Math.round(w?.usedPercent ?? 0);

// The bar lists each reported window, the five-hour one first.
function headline(snap: { fiveHour: UsageWindow | null; sevenDay: UsageWindow | null }): string[] {
  const parts = [
    snap.fiveHour && `5h ${pct(snap.fiveHour)}%`,
    snap.sevenDay && `7d ${pct(snap.sevenDay)}%`,
  ];
  return parts.filter((x): x is string => Boolean(x));
}

const usageControl = (snap: unknown) => [{ channel: IPC.agentUsageGet, response: snap }];
const item = (page: Page) => page.locator('[data-testid="agent-usage-status"]');
const text = (page: Page) => page.locator('[data-testid="agent-usage-text"]');
const windowsOf = (page: Page) => page.locator('[data-testid="agent-usage-window"]');

test('hidden outside the ADE module', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: usageControl(snapshot(23, 41)) });
  await expect(item(page)).toHaveCount(0);
});

test('shows both windows, and the tooltip lists both reset times and the source line', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, usageControl(snapshot(23.4, 41.2)));
  await expect(windowsOf(page)).toHaveText(['5h 23%', '7d 41%']);
  await expect(item(page)).toHaveAttribute(
    'aria-label',
    'Usage limits: Five-hour 23% and Weekly 41%',
  );
  await expect(item(page)).not.toHaveClass(/(^|\s)text-(warn|error)(\s|$)/);
  await item(page).hover();
  const tip = page.locator('[data-testid="agent-usage-tooltip"]');
  await expect(tip.locator('[data-testid="tooltip-details-title"]')).toHaveText(
    'Claude Code usage limits',
  );
  const row = (label: string) =>
    tip.locator(`[data-testid="tooltip-details-row"][data-label="${label}"]`);
  await expect(row('Session (5-hour)')).toContainText('23% used');
  await expect(row('Session (5-hour)')).toContainText('Resets in 2h');
  await expect(row('Weekly')).toContainText('41% used');
  await expect(row('Weekly')).toContainText('Resets in');
  await expect(tip.locator('[data-testid="agent-usage-tip-bar"]')).toHaveCount(2);
  await expect(tip.locator('[data-testid="tooltip-details-hint"]')).toHaveText(
    'From a Claude Code session, 5m ago.',
  );
});

// Computed colours of the item, its icon and every text-bearing element inside it.
const widgetColours = (page: Page) =>
  item(page).evaluate((root) => {
    const colour = (el: Element) => getComputedStyle(el).color;
    const out = [colour(root)];
    for (const icon of root.querySelectorAll('.codicon')) out.push(colour(icon));
    for (const el of root.querySelectorAll('*'))
      if (Array.from(el.childNodes).some((n) => n.nodeType === 3 && n.textContent?.trim()))
        out.push(colour(el));
    return out;
  });
const envColour = (page: Page) =>
  page.locator('[data-testid="status-environment"]').evaluate((el) => getComputedStyle(el).color);

// Unhovered, every part shares one colour, equal to the neighbouring status item.
async function expectOneColour(page: Page): Promise<string> {
  await page.mouse.move(0, 0);
  const colours = await widgetColours(page);
  expect(new Set(colours).size).toBe(1);
  expect(colours[0]).toBe(await envColour(page));
  await expect(item(page)).not.toHaveAttribute('data-tone', /.+/);
  return colours[0];
}

test('one colour and spaced parts', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, usageControl(snapshot(23, 41)));
  await expect(windowsOf(page)).toHaveText(['5h 23%', '7d 41%']);
  const calm = await expectOneColour(page);

  const box = (selector: string, nth = 0) =>
    page
      .locator(selector)
      .nth(nth)
      .evaluate((el) => {
        const r = el.getBoundingClientRect();
        return { left: r.left, right: r.right, width: r.width };
      });
  const gap = (selector: string) =>
    page
      .locator(selector)
      .first()
      .evaluate((el) => getComputedStyle(el).columnGap);
  // Label to value, then window to window: spacing only.
  expect(await gap('[data-testid="agent-usage-window"]')).toBe('6px');
  expect(await gap('[data-testid="agent-usage-text"]')).toBe('16px');
  const label = await box('[data-testid="agent-usage-label"]');
  const value = await box('[data-testid="agent-usage-value"]');
  expect(Math.abs(value.left - label.right - 6)).toBeLessThanOrEqual(0.5);
  const first = await box('[data-testid="agent-usage-window"]', 0);
  const second = await box('[data-testid="agent-usage-window"]', 1);
  expect(Math.abs(second.left - first.right - 16)).toBeLessThanOrEqual(0.5);
  await expect(page.locator('[data-testid="agent-usage-divider"]')).toHaveCount(0);

  await emitWailsEvent(page, IPC.agentUsage, snapshot(85, 41));
  await expect(windowsOf(page)).toHaveText(['5h 85%', '7d 41%']);
  expect(await expectOneColour(page)).toBe(calm);
  await emitWailsEvent(page, IPC.agentUsage, snapshot(85, 97));
  await expect(windowsOf(page)).toHaveText(['5h 85%', '7d 97%']);
  expect(await expectOneColour(page)).toBe(calm);
  await emitWailsEvent(page, IPC.agentUsage, snapshot(85, 41));
  await expect(windowsOf(page)).toHaveText(['5h 85%', '7d 41%']);

  // A visible divider separates the environment item from the usage item.
  const env = await box('[data-testid="status-environment"]');
  const lead = await box('[data-testid="agent-usage-lead-divider"]');
  const usage = await box('[data-testid="agent-usage-status"]');
  expect(lead.left).toBeGreaterThanOrEqual(env.right);
  expect(usage.left).toBeGreaterThanOrEqual(lead.right);

  await item(page).hover();
  const tip = page.locator('[data-testid="agent-usage-tooltip"]');
  const dt = await tip
    .locator('dt')
    .first()
    .evaluate((el) => getComputedStyle(el).color);
  const used = await tip
    .locator('[data-testid="agent-usage-tip-used"]')
    .nth(1)
    .evaluate((el) => {
      const s = getComputedStyle(el);
      return { color: s.color, weight: Number(s.fontWeight) };
    });
  expect(used.color).not.toBe(dt);
  expect(used.weight).toBeGreaterThanOrEqual(500);
  // A warn row's bar is toned, a calm row's keeps the default fill.
  const fill = (nth: number) =>
    tip
      .locator('[data-testid="agent-usage-tip-bar"] [data-slot="progress-indicator"]')
      .nth(nth)
      .evaluate((el) => getComputedStyle(el).backgroundColor);
  expect(await fill(0)).not.toBe(await fill(1));
});

test('the loading state says it is reading', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.agentUsageGet, response: snapshot(23, 41), hold: true },
  ]);
  await expect(text(page)).toHaveText('–');
  await item(page).hover();
  await expect(page.locator('[data-testid="agent-usage-tooltip"]')).toContainText(
    'Reading usage limits…',
  );
});

test('the readout uses the interface font like the rest of the bar', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, usageControl(snapshot(23, 41)));
  const family = (selector: string) =>
    page
      .locator(selector)
      .first()
      .evaluate((el) => getComputedStyle(el).fontFamily);
  expect(await family('[data-testid="agent-usage-text"]')).toBe(await family('body'));
});

test('contract: a session snapshot shows its windows', async ({ relaunch }) => {
  const snap = fromContract('AgentUsageService.Get#session');
  const { window: page } = await openPlan(relaunch, usageControl(snap));
  await expect(windowsOf(page)).toHaveText(headline(snap));
  await item(page).hover();
  await expect(page.locator('[data-testid="agent-usage-tooltip"]')).toContainText(
    'From a Claude Code session',
  );
});

test('contract: one window only shows only that window', async ({ relaunch }) => {
  const snap = fromContract('AgentUsageService.Get#expired');
  expect(snap.sevenDay).toBeNull();
  const { window: page } = await openPlan(relaunch, usageControl(snap));
  await expect(windowsOf(page)).toHaveText(headline(snap));
});

test('the usage item sits in the left group right after the environment, with the dashboard icon', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, usageControl(snapshot(23, 41)));
  const left = page.locator('[data-testid="status-bar-left"] [data-testid="agent-usage-status"]');
  await expect(left).toBeVisible();
  const env = await page.locator('[data-testid="status-environment"]').boundingBox();
  const usage = await item(page).boundingBox();
  if (!(env && usage)) throw new Error('status bar item not laid out');
  expect(usage.x).toBeGreaterThanOrEqual(env.x + env.width);
  await expect(item(page).locator('.codicon-dashboard')).toHaveCount(1);
});

test('no tone at warn or error levels', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, usageControl(snapshot(23, 10)));
  const calm = await expectOneColour(page);
  await emitWailsEvent(page, IPC.agentUsage, snapshot(85, 10));
  await expect(windowsOf(page)).toHaveText(['5h 85%', '7d 10%']);
  expect(await expectOneColour(page)).toBe(calm);
  await emitWailsEvent(page, IPC.agentUsage, snapshot(85, 97));
  await expect(windowsOf(page)).toHaveText(['5h 85%', '7d 97%']);
  expect(await expectOneColour(page)).toBe(calm);
});

test('shows a dash and the hint before any session reported', async ({ relaunch }) => {
  const { window: page } = await openPlan(
    relaunch,
    usageControl({
      state: 'waiting',
      fiveHour: null,
      sevenDay: null,
      updatedAt: 0,
    }),
  );
  await expect(text(page)).toHaveText('–');
  await item(page).hover();
  await expect(page.locator('[data-testid="agent-usage-tooltip"]')).toContainText(
    'Start a Claude Code session to see usage',
  );
});

test('shows unavailable when the read fails', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.agentUsageGet, error: { code: 'internal', message: 'boom' } },
  ]);
  await expect(text(page)).toHaveText('–');
  await expect(item(page)).toHaveAttribute('aria-label', 'Usage limits: –');
  await expectOneColour(page);
});

test('a pushed snapshot replaces the shown values', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, usageControl(snapshot(10, 20)));
  await expect(windowsOf(page)).toHaveText(['5h 10%', '7d 20%']);
  await emitWailsEvent(page, IPC.agentUsage, snapshot(30, 40));
  await expect(windowsOf(page)).toHaveText(['5h 30%', '7d 40%']);
});

test('hidden while the setting is off', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    ...usageControl(snapshot(23, 41)),
    {
      channel: IPC.settingsGetAll,
      response: {
        ...defaultSettings,
        agent: { ...defaultSettings.agent, usageEnabled: false },
      },
    },
  ]);
  await expect(page.locator('[data-testid="ade-plan"]')).toBeVisible();
  await expect(item(page)).toHaveCount(0);
});

test('the Settings switch saves agent.usageEnabled', async ({ relaunch }) => {
  const { window: page, control } = await relaunch();
  await emitWailsEvent(page, IPC.openSettings, undefined);
  await page.locator('[data-testid="settings-section-Agent"]').click();
  const sw = page.locator('[data-testid="settings-agent-usage"]');
  await expect(sw).toHaveAttribute('aria-checked', 'true');
  await sw.click();
  await page.locator('[data-testid="settings-save"]').click();
  await expect
    .poll(() => control.log().find((e) => e.channel === IPC.settingsSet)?.args)
    .toEqual({ patch: { agent: { usageEnabled: false } } });
});
