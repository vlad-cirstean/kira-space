import { test } from '../ui/fixtures';
import { openPlan, openTask } from '../ui/support/adeV2';

// Prints `ADECALLS` lines: bound calls per user action, duplicates (same channel and args twice
// in one action) flagged; asserts nothing. `bunx playwright test
// -c apps/kira-space/playwright.perf.config.ts --project=perf ade-calls`.

type Log = { channel: string; args?: unknown }[];

function report(action: string, log: Log): void {
  const byChannel = new Map<string, number>();
  const byKey = new Map<string, number>();
  for (const e of log) {
    byChannel.set(e.channel, (byChannel.get(e.channel) ?? 0) + 1);
    const k = `${e.channel} ${JSON.stringify(e.args ?? null)}`;
    byKey.set(k, (byKey.get(k) ?? 0) + 1);
  }
  const summary = [...byChannel].map(([c, n]) => `${c.replace('kira:', '')}=${n}`).join(' ');
  console.log(`ADECALLS ${action} total=${log.length} ${summary}`);
  for (const [k, n] of byKey)
    if (n > 1) console.log(`ADECALLS ${action} DUP x${n} ${k.slice(0, 200)}`);
}

test('ade bound calls per action', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch);
  await page.waitForTimeout(500);
  report('boardOpen(plan, from launch)', control.log());
  const at = (): number => control.log().length;
  const since = (n: number): Log => control.log().slice(n);

  let n = at();
  await openTask(page, 'T_alerts');
  await page.waitForTimeout(500);
  report('taskOpen T_alerts', since(n));

  n = at();
  await openTask(page, 'T_cart');
  await page.waitForTimeout(500);
  report('taskSwitch T_alerts->T_cart', since(n));

  n = at();
  await openTask(page, 'T_alerts');
  await page.waitForTimeout(500);
  report('taskSwitch back T_cart->T_alerts', since(n));

  n = at();
  await page.locator('[data-testid="ade-panel-tab-activity"]').click();
  await page.waitForTimeout(500);
  report('panelTab activity', since(n));
});
