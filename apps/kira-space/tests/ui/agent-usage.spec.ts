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
    source: 'session',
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
    source: string;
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
function headline(snap: { fiveHour: UsageWindow | null; sevenDay: UsageWindow | null }): string {
  const parts = [
    snap.fiveHour && `Five-hour ${pct(snap.fiveHour)}%`,
    snap.sevenDay && `Weekly ${pct(snap.sevenDay)}%`,
  ];
  return parts.filter(Boolean).join(' \u00b7 ');
}

const usageControl = (snap: unknown) => [{ channel: IPC.agentUsageGet, response: snap }];
const item = (page: Page) => page.locator('[data-testid="agent-usage-status"]');
const text = (page: Page) => page.locator('[data-testid="agent-usage-text"]');

test('hidden outside the ADE module', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: usageControl(snapshot(23, 41)) });
  await expect(item(page)).toHaveCount(0);
});

test('shows both windows, and the tooltip lists both reset times and the source', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, usageControl(snapshot(23.4, 41.2)));
  await expect(text(page)).toHaveText('Five-hour 23% \u00b7 Weekly 41%');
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
  await expect(row('Session (5-hour)')).toContainText('23% used, resets in 2h');
  await expect(row('Weekly')).toContainText('41% used, resets in');
  await expect(tip.locator('[data-testid="tooltip-details-hint"]')).toHaveText(
    'From a Claude Code session, 5m ago.',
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

test('contract: a session snapshot shows its windows and source', async ({ relaunch }) => {
  const snap = fromContract('AgentUsageService.Get#session');
  const { window: page } = await openPlan(relaunch, usageControl(snap));
  await expect(text(page)).toHaveText(headline(snap));
  await item(page).hover();
  await expect(page.locator('[data-testid="agent-usage-tooltip"]')).toContainText(
    'From a Claude Code session',
  );
});

test('contract: a run snapshot names the run source', async ({ relaunch }) => {
  const snap = fromContract('AgentUsageService.Get#run');
  const { window: page } = await openPlan(relaunch, usageControl(snap));
  await expect(text(page)).toHaveText(headline(snap));
  await item(page).hover();
  await expect(page.locator('[data-testid="agent-usage-tooltip"]')).toContainText(
    'From a background ADE run',
  );
});

test('contract: one window only shows only that window', async ({ relaunch }) => {
  const snap = fromContract('AgentUsageService.Get#expired');
  expect(snap.sevenDay).toBeNull();
  const { window: page } = await openPlan(relaunch, usageControl(snap));
  await expect(text(page)).toHaveText(headline(snap));
});

test('the usage item sits in the right group before the metrics, with the dashboard icon', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, usageControl(snapshot(23, 41)));
  await emitWailsEvent(page, IPC.appMetrics, {
    cpuPercent: 3.4,
    memoryBytes: 512 * 1024 * 1024,
    logicalCPUs: 8,
    processCount: 1,
    app: { cpuPercent: 3.4, memoryBytes: 512 * 1024 * 1024, processCount: 1 },
    agents: { cpuPercent: 0, memoryBytes: 0, processCount: 0 },
    scripts: { cpuPercent: 0, memoryBytes: 0, processCount: 0 },
  });
  const metrics = page.locator('[data-testid="app-metrics"]');
  await expect(metrics).toBeVisible();
  const usage = await item(page).boundingBox();
  const metricsBox = await metrics.boundingBox();
  const viewport = page.viewportSize();
  if (!(usage && metricsBox && viewport)) throw new Error('status bar item not laid out');
  expect(usage.x).toBeGreaterThanOrEqual(viewport.width / 2);
  expect(usage.x + usage.width).toBeLessThanOrEqual(metricsBox.x);
  await expect(item(page).locator('.codicon-dashboard')).toHaveCount(1);
});

test('warns at 80 percent and errors at 95 percent', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, usageControl(snapshot(85, 10)));
  await expect(item(page)).toHaveAttribute('data-tone', 'warn');
  await emitWailsEvent(page, IPC.agentUsage, snapshot(85, 97));
  await expect(text(page)).toHaveText('Five-hour 85% \u00b7 Weekly 97%');
  await expect(item(page)).toHaveAttribute('data-tone', 'error');
});

test('shows a dash and the hint before any session reported', async ({ relaunch }) => {
  const { window: page } = await openPlan(
    relaunch,
    usageControl({
      state: 'waiting',
      source: '',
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
  await expect(text(page)).toHaveText('Five-hour 10% \u00b7 Weekly 20%');
  await emitWailsEvent(page, IPC.agentUsage, snapshot(30, 40));
  await expect(text(page)).toHaveText('Five-hour 30% \u00b7 Weekly 40%');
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
