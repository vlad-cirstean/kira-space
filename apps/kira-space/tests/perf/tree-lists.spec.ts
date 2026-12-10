import { flick, startFrames, stopFrames } from '@workbench/testing/ui/perfProbe';
import { taskFilesWindowTest as test } from '../ui/fixtures';
import { FILES_BRANCH, openFilesWindow, taskDirSnaps, taskFilesControl } from '../ui/support/adeV2';

// Prints `TREEPERF` lines, asserts nothing: ADE file tree with one folder of N entries, N from
// `KIRA_TREE_FILES` (default 5000,50000): expand time (click to first child row), mounted rows,
// momentum flick frames. `bunx playwright test -c apps/kira-space/playwright.perf.config.ts
// --project=perf tree-lists`.

const SIZES = (process.env.KIRA_TREE_FILES ?? '5000,50000').split(',').map(Number);

for (const n of SIZES) {
  test(`ade file tree, ${n} entries`, async ({ relaunch }) => {
    test.setTimeout(300_000);
    const names = Array.from({ length: n }, (_, i) => `file${String(i).padStart(5, '0')}.ts`);
    const control = taskFilesControl([...taskDirSnaps(FILES_BRANCH, { '': ['big/'], big: names })]);
    const { window: page } = await openFilesWindow(relaunch, control);
    const rows = page.locator('[data-testid="ade-files-row"]');
    await rows.first().waitFor();
    const big = page.locator('[data-testid="ade-files-row"][data-path="big"]');
    const t0 = Date.now();
    await big.click();
    await page.locator('[data-testid="ade-files-row"][data-path="big/file00000.ts"]').waitFor();
    const expandMs = Date.now() - t0;
    await page.evaluate(
      () => new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r()))),
    );
    const settledMs = Date.now() - t0;
    const mounted = await rows.count();
    const dom = await page.evaluate(() => document.getElementsByTagName('*').length);
    const tree = page.locator('[data-testid="ade-files-tree"]');
    await tree.hover();
    const out: string[] = [];
    for (const [label, opts] of [
      ['down', { startDelta: 120 }],
      ['up', { startDelta: 120, direction: -1 as const }],
      ['hard-down', { startDelta: 250 }],
    ] as const) {
      await page.waitForTimeout(1000);
      await startFrames(page);
      const { distancePx } = await flick(page, opts);
      const f = await stopFrames(page);
      out.push(
        `${label} ${Math.round(distancePx)}px p50=${f.p50Ms.toFixed(0)} p95=${f.p95Ms.toFixed(0)} max=${f.maxMs.toFixed(0)} over50=${f.over50Ms} over100=${f.over100Ms}`,
      );
    }
    console.log(
      `TREEPERF ade-files n=${n} expandMs=${expandMs} settledMs=${settledMs} mountedRows=${mounted} dom=${dom} | ${out.join(' | ')}`,
    );
  });
}
