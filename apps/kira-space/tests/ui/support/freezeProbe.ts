import type { UiLocator, UiPage } from '@workbench/testing/ui/driver/api';
import { driverOf, settle } from '@workbench/testing/ui/driver/ops';

interface FreezeReading {
  maxGapMs: number;
  blockedMs: number;
}

/** The test host times its own replies, so the longest one is the app's longest stall. */
export async function resetFreezeProbe(page: UiPage): Promise<void> {
  driverOf(page).stalls.reset();
}

async function readFreezeProbe(page: UiPage): Promise<FreezeReading> {
  const maxGapMs = Math.round(driverOf(page).stalls.longestMs());
  const blockedMs = maxGapMs > 50 ? maxGapMs : 0;
  return { maxGapMs, blockedMs };
}

export async function expectResponsive(
  page: UiPage,
  label: string,
  budgetMs: number,
): Promise<void> {
  const r = await readFreezeProbe(page);
  console.log(`freeze-probe ${label}: maxGapMs=${r.maxGapMs} blockedMs=${r.blockedMs}`);
  if (r.maxGapMs > budgetMs) {
    throw new Error(
      `${label}: frame gap ${r.maxGapMs} ms over ${budgetMs} ms budget (blocked ${r.blockedMs} ms)`,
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
