import type { UiLocator, UiPage } from '@workbench/testing/ui/driver/api';
import { otherDriver, settle, webPage } from '@workbench/testing/ui/driver/web';

export interface FreezeReading {
  maxGapMs: number;
  blockedMs: number;
  longTasks: number;
  bodyPointerEvents: string;
}

interface ProbeWindow {
  __kiraFreeze: { reset(): void; read(): FreezeReading };
}

/**
 * Installs a rAF-gap probe on every navigation; WebKit has no `longtask` entries, so the frame gap
 * is the assertion.
 */
export async function installFreezeProbe(page: UiPage): Promise<void> {
  // A GPUI host times its own replies.
  if (otherDriver(page)) return;
  await webPage(page).addInitScript(() => {
    let last = performance.now();
    let maxGap = 0;
    let blocked = 0;
    let longTasks = 0;
    const tick = (now: number) => {
      const gap = now - last;
      last = now;
      if (gap > maxGap) maxGap = gap;
      if (gap > 50) blocked += gap;
      requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
    try {
      if (PerformanceObserver.supportedEntryTypes.includes('longtask')) {
        new PerformanceObserver((l) => {
          longTasks += l.getEntries().length;
        }).observe({ entryTypes: ['longtask'] });
      }
    } catch {
      // diagnostics only
    }
    (globalThis as unknown as ProbeWindow).__kiraFreeze = {
      reset() {
        last = performance.now();
        maxGap = 0;
        blocked = 0;
        longTasks = 0;
      },
      read() {
        // Count the still-running frame: a freeze in progress has no next rAF yet.
        const open = performance.now() - last;
        return {
          maxGapMs: Math.round(Math.max(maxGap, open)),
          blockedMs: Math.round(blocked + (open > 50 ? open : 0)),
          longTasks,
          bodyPointerEvents: getComputedStyle(document.body).pointerEvents,
        };
      },
    };
  });
}

export async function resetFreezeProbe(page: UiPage): Promise<void> {
  const driver = otherDriver(page);
  if (driver) return driver.stalls.reset();
  return webPage(page).evaluate(() => (globalThis as unknown as ProbeWindow).__kiraFreeze.reset());
}

export async function readFreezeProbe(page: UiPage): Promise<FreezeReading> {
  const driver = otherDriver(page);
  if (driver) {
    const maxGapMs = Math.round(driver.stalls.longestMs());
    const blockedMs = maxGapMs > 50 ? maxGapMs : 0;
    return { maxGapMs, blockedMs, longTasks: 0, bodyPointerEvents: '' };
  }
  return webPage(page).evaluate(() => (globalThis as unknown as ProbeWindow).__kiraFreeze.read());
}

export async function expectResponsive(
  page: UiPage,
  label: string,
  budgetMs: number,
): Promise<void> {
  const r = await readFreezeProbe(page);
  console.log(
    `freeze-probe ${label}: maxGapMs=${r.maxGapMs} blockedMs=${r.blockedMs} longTasks=${r.longTasks}`,
  );
  if (r.bodyPointerEvents === 'none') throw new Error(`${label}: body pointer-events is none`);
  if (r.maxGapMs > budgetMs) {
    throw new Error(
      `${label}: frame gap ${r.maxGapMs} ms over ${budgetMs} ms budget (blocked ${r.blockedMs} ms, ${r.longTasks} long tasks)`,
    );
  }
}

export async function measureClickLatency(
  page: UiPage,
  target: UiLocator,
  changed: () => Promise<boolean>,
  timeoutMs = 30_000,
): Promise<number> {
  const start = Date.now();
  await target.click({ timeout: timeoutMs });
  while (!(await changed())) {
    if (Date.now() - start > timeoutMs) throw new Error('click had no visible effect');
    await settle(page, 'the next sample of the frame probe', 10);
  }
  return Date.now() - start;
}
