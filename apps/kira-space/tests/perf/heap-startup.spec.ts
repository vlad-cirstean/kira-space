import { expect, test } from '../ui/fixtures';
import { adeV2Control } from '../ui/support/adeV2';

// Chromium (matches the `heap` project: CDP). Prints `STARTUP` lines, asserts nothing: reload of
// the built test bundle over the mocked wire, navigation to first contentful paint, to the mode
// tabs (shell), to the first ADE card; long tasks before the card; eager script bytes.
// `bunx playwright test -c apps/kira-space/playwright.perf.config.ts --project=heap heap-startup`.

const RELOADS = Number(process.env.KIRA_STARTUP_RELOADS ?? 9);

test('startup: reload to first board paint', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: adeV2Control() });
  await page.addInitScript(() => {
    const w = window as unknown as Record<string, number>;
    const watch = (key: string, sel: string): void => {
      const check = (): boolean => {
        if (w[key] !== undefined || !document.querySelector(sel)) return false;
        w[key] = performance.now();
        return true;
      };
      const start = (): void => {
        if (check()) return;
        const obs = new MutationObserver(() => {
          if (check()) obs.disconnect();
        });
        obs.observe(document, { subtree: true, childList: true });
      };
      document.addEventListener('DOMContentLoaded', start, { once: true });
      if (document.readyState !== 'loading') start();
    };
    (w as unknown as { __lts: number[][] }).__lts = [];
    new PerformanceObserver((l) => {
      for (const e of l.getEntries())
        (w as unknown as { __lts: number[][] }).__lts.push([e.startTime, e.duration]);
    }).observe({ type: 'longtask', buffered: true });
    watch('__shellAt', '[data-testid="mode-tab"]');
    watch('__cardAt', '[data-testid="ade-card"]');
  });
  const rows: Record<string, number | string>[] = [];
  for (let i = 0; i < RELOADS + 1; i++) {
    await page.reload();
    await expect(page.locator('[data-testid="ade-card"]').first()).toBeVisible();
    await page.evaluate(
      () => new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r()))),
    );
    const r = await page.evaluate(() => {
      const w = window as unknown as Record<string, number>;
      const nav = performance.getEntriesByType('navigation')[0] as PerformanceNavigationTiming;
      const fcp = performance.getEntriesByName('first-contentful-paint')[0]?.startTime ?? -1;
      const scripts = (
        performance.getEntriesByType('resource') as PerformanceResourceTiming[]
      ).filter((e) => e.initiatorType === 'script' || e.name.endsWith('.js'));
      const lts = ((window as unknown as { __lts: number[][] }).__lts ?? []).filter(
        ([st]) => st < (w.__cardAt ?? 1e9),
      );
      const top = scripts
        .slice()
        .sort((a, b) => b.decodedBodySize - a.decodedBodySize)
        .slice(0, 6)
        .map(
          (e) =>
            `${e.name.split('/').pop()}=${(e.decodedBodySize / 1024).toFixed(0)}KB@${e.responseEnd.toFixed(0)}ms`,
        )
        .join(' ');
      return {
        lt: lts.reduce((x, e) => x + e[1], 0),
        ltn: lts.length,
        topText: top,
        dcl: nav.domContentLoadedEventEnd,
        load: nav.loadEventEnd,
        fcp,
        shell: w.__shellAt ?? -1,
        card: w.__cardAt ?? -1,
        scripts: scripts.length,
        scriptKB: scripts.reduce((s, e) => s + e.decodedBodySize, 0) / 1024,
      };
    });
    if (i === 0) continue; // the first reload warms the HTTP cache
    rows.push(r);
  }
  const med = (k: string): string => {
    const v = rows.map((r) => r[k] as number).sort((a, b) => a - b);
    return `${v[Math.floor(v.length / 2)].toFixed(1)} [${v[0].toFixed(1)}-${v[v.length - 1].toFixed(1)}]`;
  };
  console.log(
    `STARTUP reloads=${rows.length} dcl=${med('dcl')} fcp=${med('fcp')} shell=${med('shell')} card=${med('card')} load=${med('load')} scripts=${med('scripts')} scriptKB=${med('scriptKB')}`,
  );
  console.log(
    `STARTUP longTasksBeforeCard ms=${med('lt')} count=${med('ltn')} biggest scripts (last reload): ${rows[rows.length - 1].topText}`,
  );
});
