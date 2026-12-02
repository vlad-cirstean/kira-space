import { join } from 'node:path';
import { test as base, type Page } from '@playwright/test';
import { startServer, type UiServer } from './server.ts';
import { dumpComputedStyles } from './styleProbe.ts';

/**
 * The shared frame of the app's `tests/ui/fixtures.ts`: a worker-scoped static server,
 * console-error collection, and a `relaunch()` that opens a fresh page, installs mocks before the
 * first navigation, and waits for the shell to boot. What gets installed, and what `KiraApp`
 * carries beyond `window`, is `installMocks`.
 */
export interface UiFixturesOptions {
  /** Playwright's own `BrowserContextOptions.timezoneId`. */
  readonly timezoneId?: string;
  /** Pins the boot-time wall clock (Playwright's own `page.clock`) to a known
   *  instant — for a spec that needs a deterministic weekday (weekend hatching, Monday separators)
   *  rather than whatever day the suite happens to run on. Installed before the first navigation,
   *  so the app's own `new Date()`/`Date.now()` reads read this pinned instant from its very
   *  first render, then `resume()`s immediately: real timers (TanStack retries, `useTimeoutFn`
   *  resets, `useIntervalFn` ticks) keep advancing at 1x from that pinned start, rather than
   *  freezing — only "which real day is `today`" is pinned, not "does time pass". */
  readonly clockTime?: number | string | Date;
  /** Replaces the default 1440 x 960 window. Used by the presentation screenshots (P280). */
  readonly viewport?: { readonly width: number; readonly height: number };
  /** Playwright's `deviceScaleFactor`; browser default when unset. */
  readonly deviceScaleFactor?: number;
  /** Playwright's `locale`; browser default when unset. */
  readonly locale?: string;
  /** Runs before the first navigation, after the clock and before the mocks (e.g. `addInitScript`). */
  readonly prepare?: (page: Page) => Promise<void>;
}

export interface UiFixturesConfig<TExtra extends object, TOptions extends UiFixturesOptions> {
  readonly distDir: string;
  /** Registers this launch's mocks (`page.route`/`addInitScript`) and returns `KiraApp`'s own
   *  extra fields beyond `window` — called, and must resolve, before `relaunch()`'s one
   *  navigation. */
  readonly installMocks: (page: Page, options: TOptions | undefined) => Promise<TExtra>;
  /** The selector `relaunch()` waits for once the page has navigated. Defaults to
   *  `'[data-testid="status-bar"]'`. */
  readonly readySelector?: string;
}

export type KiraApp<TExtra extends object> = { window: Page } & TExtra;

export type Relaunch<TExtra extends object, TOptions extends UiFixturesOptions> = (
  options?: TOptions,
) => Promise<KiraApp<TExtra>>;

interface KiraFixtures<TExtra extends object, TOptions extends UiFixturesOptions> {
  consoleErrors: string[];
  relaunch: Relaunch<TExtra, TOptions>;
  kira: KiraApp<TExtra>;
}

interface KiraWorkerFixtures {
  uiServer: UiServer;
}

export function createUiFixtures<
  TExtra extends object,
  TOptions extends UiFixturesOptions = UiFixturesOptions,
>(config: UiFixturesConfig<TExtra, TOptions>) {
  const readySelector = config.readySelector ?? '[data-testid="status-bar"]';

  return base.extend<KiraFixtures<TExtra, TOptions>, KiraWorkerFixtures>({
    uiServer: [
      // biome-ignore lint/correctness/noEmptyPattern: Playwright requires a literal destructuring pattern here, even with no fixture deps.
      async ({}, use) => {
        const server = await startServer(config.distDir);
        await use(server);
        await server.close();
      },
      { scope: 'worker' },
    ],

    // biome-ignore lint/correctness/noEmptyPattern: Playwright requires a literal destructuring pattern here, even with no fixture deps.
    consoleErrors: async ({}, use) => {
      await use([]);
    },

    relaunch: async ({ browser, uiServer, consoleErrors }, use, testInfo) => {
      let current: Page | undefined;
      let launches = 0;
      // `KIRA_STYLE_PROBE` names a directory: dump computed styles before each page closes.
      const closeCurrent = async (): Promise<void> => {
        if (!current) return;
        const dir = process.env.KIRA_STYLE_PROBE;
        if (dir) {
          const slug = testInfo.titlePath.join('--').replace(/[^\w.-]+/g, '_');
          await dumpComputedStyles(current, join(dir, `${slug}.${launches}.json`));
        }
        await current.close();
      };

      const launch = async (options?: TOptions): Promise<KiraApp<TExtra>> => {
        await closeCurrent();
        launches++;
        const page = await browser.newPage({
          timezoneId: options?.timezoneId,
          locale: options?.locale,
          deviceScaleFactor: options?.deviceScaleFactor,
          viewport: options?.viewport,
        });
        page.on('console', (msg) => {
          if (msg.type() === 'error') consoleErrors.push(msg.text());
        });
        if (!options?.viewport) await page.setViewportSize({ width: 1440, height: 960 });

        // Must land before the first navigation — same rule as installMocks below.
        if (options?.clockTime !== undefined) {
          await page.clock.install({ time: options.clockTime });
          await page.clock.resume();
        }

        await options?.prepare?.(page);

        // Must land before the first navigation — same rule as above.
        const extra = await config.installMocks(page, options);

        await page.goto(uiServer.url);
        await page.waitForSelector(readySelector);

        current = page;
        return { window: page, ...extra } as KiraApp<TExtra>;
      };

      await use(launch);

      await closeCurrent();
    },

    kira: async ({ relaunch }, use) => {
      await use(await relaunch());
    },
  });
}

export { expect } from '@playwright/test';
