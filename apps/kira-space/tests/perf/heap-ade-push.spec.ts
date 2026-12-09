import { expect, test } from '../ui/fixtures';
import { adeBoard, adeV2Control } from '../ui/support/adeV2';
import { IPC } from '../ui/support/ipcChannels';
import { emitWailsEvent } from '../ui/support/mockRuntime';

// Chromium (matches the `heap` project: CDP-capable). Prints `ADEPUSH` lines, asserts nothing:
// one board push on a board of N tasks, N from `KIRA_PUSH_TASKS` (default 20 and 200). With a
// dev-mode bundle (`NODE_ENV=development KIRA_DEBUG_HOOKS=1 vite build --mode development
// --minify false`) it also counts Vue `component:updated` per component name per push
// (`ADEPUSH updates`); on the minified test bundle only frame cost and DOM mutations are
// measured. Run: `bunx playwright test -c apps/kira-space/playwright.perf.config.ts
// --project=heap heap-ade-push`.

const SIZES = (process.env.KIRA_PUSH_TASKS ?? '20,200').split(',').map(Number);
const PUSHES = 15;

for (const tasks of SIZES) {
  test(`ade push: ${tasks} tasks`, async ({ relaunch }) => {
    const make = (tag: string) =>
      adeBoard((b) => {
        const base = b.tasks.slice();
        let k = 0;
        while (b.tasks.length < tasks) {
          const src = base[k % base.length];
          const copy = structuredClone(src) as typeof src;
          copy.id = `${src.id}_x${k}`;
          copy.title = `${String(src.title)} #${k}`;
          b.tasks.push(copy);
          k++;
        }
        // The push changes one task, as a real one does.
        b.tasks[0].title = `${String(b.tasks[0].title)} ${tag}`;
      });
    const { window: page, control } = await relaunch({
      control: adeV2Control([{ channel: IPC.adeTaskBoard, response: make('0') }]),
    });
    await page.addInitScript(() => {
      const w = window as unknown as Record<string, unknown>;
      const upd = { on: false, counts: new Map<string, number>() };
      w.__adeUpd = upd;
      w.__VUE_DEVTOOLS_GLOBAL_HOOK__ = {
        enabled: true,
        emit(ev: string, ...a: { type?: { name?: string; __name?: string } }[]) {
          if (ev !== 'component:updated' || !upd.on) return;
          const c = a[3] as { type?: { name?: string; __name?: string } } | undefined;
          const n = c?.type?.name || c?.type?.__name || 'anon';
          upd.counts.set(n, (upd.counts.get(n) ?? 0) + 1);
        },
        on() {},
        once() {},
        off() {},
        appRecords: [],
        apps: [],
      };
    });
    await page.reload();
    const cards = page.locator('[data-testid="ade-card"]');
    await expect(cards.first()).toBeVisible();
    const shown = await cards.count();
    await page.evaluate(() => {
      const w = window as unknown as Record<string, unknown>;
      const m = { mutations: 0, longTaskMs: 0, longTasks: 0 };
      w.__adeM = m;
      new MutationObserver((r) => {
        m.mutations += r.length;
      }).observe(document.body, {
        subtree: true,
        childList: true,
        attributes: true,
        characterData: true,
      });
      new PerformanceObserver((l) => {
        for (const e of l.getEntries()) {
          m.longTasks++;
          m.longTaskMs += e.duration;
        }
      }).observe({ entryTypes: ['longtask'] });
    });
    const frame = (): Promise<number> =>
      page.evaluate(
        () =>
          new Promise<number>((r) => {
            const t0 = performance.now();
            requestAnimationFrame(() => requestAnimationFrame(() => r(performance.now() - t0)));
          }),
      );
    const ms: number[] = [];
    const mut: number[] = [];
    await frame();
    for (let i = 1; i <= PUSHES; i++) {
      control.respond(IPC.adeTaskBoard, make(String(i)));
      await page.evaluate(() => {
        const w = window as unknown as {
          __adeM: { mutations: number };
          __adeUpd: { on: boolean; counts: Map<string, number> };
        };
        w.__adeM.mutations = 0;
        w.__adeUpd.on = true;
        (window as unknown as { __t0: number }).__t0 = performance.now();
      });
      await emitWailsEvent(page, IPC.adeTaskBoardChanged, null);
      await expect.poll(() => cards.first().textContent(), { timeout: 10_000 }).toContain(` ${i}`);
      ms.push(
        await page.evaluate(
          () =>
            new Promise<number>((r) =>
              requestAnimationFrame(() =>
                requestAnimationFrame(() =>
                  r(performance.now() - (window as unknown as { __t0: number }).__t0),
                ),
              ),
            ),
        ),
      );
      mut.push(
        await page.evaluate(
          () => (window as unknown as { __adeM: { mutations: number } }).__adeM.mutations,
        ),
      );
      await page.evaluate(() => {
        (window as unknown as { __adeUpd: { on: boolean } }).__adeUpd.on = false;
      });
    }
    const med = (a: number[]): number => [...a].sort((x, y) => x - y)[Math.floor(a.length / 2)];
    const r = await page.evaluate(() => {
      const w = window as unknown as {
        __adeM: { longTasks: number; longTaskMs: number };
        __adeUpd: { counts: Map<string, number> };
      };
      return { lt: w.__adeM, counts: [...w.__adeUpd.counts] };
    });
    console.log(
      `ADEPUSH tasks=${tasks} cardsShown=${shown} pushes=${PUSHES} emitToSettledMs median=${med(ms).toFixed(1)} min=${Math.min(...ms).toFixed(1)} max=${Math.max(...ms).toFixed(1)} domMutationsPerPush median=${med(mut)} longTasks=${r.lt.longTasks} longTaskMs=${r.lt.longTaskMs.toFixed(0)}`,
    );
    const total = r.counts.reduce((s, [, n]) => s + n, 0);
    console.log(
      `ADEPUSH updates tasks=${tasks} totalPerPush=${(total / PUSHES).toFixed(1)} ${r.counts
        .sort((a, b) => b[1] - a[1])
        .slice(0, 12)
        .map(([n, c]) => `${n}=${(c / PUSHES).toFixed(1)}`)
        .join(' ')}`,
    );
  });
}
