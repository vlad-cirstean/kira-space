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

test('label and value read apart', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, usageControl(snapshot(85, 41)));
  await expect(windowsOf(page)).toHaveText(['5h 85%', '7d 41%']);
  const style = (selector: string, nth: number) =>
    page
      .locator(selector)
      .nth(nth)
      .evaluate((el) => {
        const s = getComputedStyle(el);
        return { color: s.color, weight: Number(s.fontWeight) };
      });
  const label = await style('[data-testid="agent-usage-label"]', 1);
  const value = await style('[data-testid="agent-usage-value"]', 1);
  // An untoned value is brighter and heavier than its label.
  expect(value.color).not.toBe(label.color);
  expect(value.weight).toBeGreaterThan(label.weight);
  // A warn window colours its value, its label stays muted.
  const warnLabel = await style('[data-testid="agent-usage-label"]', 0);
  const warnValue = await style('[data-testid="agent-usage-value"]', 0);
  expect(warnLabel.color).toBe(label.color);
  expect(warnValue.color).not.toBe(value.color);
  expect(warnValue.color).not.toBe(warnLabel.color);

  const box = (selector: string, nth = 0) =>
    page
      .locator(selector)
      .nth(nth)
      .evaluate((el) => {
        const r = el.getBoundingClientRect();
        return { left: r.left, right: r.right, width: r.width };
      });
  const first = await box('[data-testid="agent-usage-window"]', 0);
  const second = await box('[data-testid="agent-usage-window"]', 1);
  const divider = await box('[data-testid="agent-usage-divider"]');
  expect(divider.width).toBeGreaterThanOrEqual(1);
  expect(
    await page
      .locator('[data-testid="agent-usage-divider"]')
      .evaluate((el) => getComputedStyle(el).backgroundColor),
  ).not.toBe('rgba(0, 0, 0, 0)');
  expect(divider.left - first.right).toBeGreaterThan(0);
  expect(second.left - divider.right).toBeGreaterThan(0);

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

test('warns at 80 percent and errors at 95 percent', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, usageControl(snapshot(85, 10)));
  await expect(item(page)).toHaveAttribute('data-tone', 'warn');
  await emitWailsEvent(page, IPC.agentUsage, snapshot(85, 97));
  await expect(windowsOf(page)).toHaveText(['5h 85%', '7d 97%']);
  await expect(item(page)).toHaveAttribute('data-tone', 'error');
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
