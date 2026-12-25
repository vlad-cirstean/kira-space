import { mkdir, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { test as base, type Page, type TestInfo } from '@playwright/test';
import { selectExpect } from './driver/expect.ts';
import { GpuiSession } from './driver/gpui.ts';
import { gpuiExpect, useGpuiSession } from './driver/gpuiExpect.ts';
import { startHost, type TestHost } from './driver/host.ts';
import { selectMarkParts } from './driver/parts.ts';
import { matchersOf, registerWebErrors } from './driver/web.ts';
import { mirrorGridState } from './driver/webState.ts';
import { LOOK_DIR, LOOK_PICTURES, lookFonts } from './look.ts';
import { startServer, type UiServer } from './server.ts';
import { dumpComputedStyles } from './styleProbe.ts';

// The only reader of the driver choice: no spec can see which one runs it.
const GPUI = process.env.KIRA_UI_DRIVER === 'gpui';
if (GPUI) {
  selectExpect(gpuiExpect);
  selectMarkParts();
}

/** Shared frame of the app's `tests/ui/fixtures.ts`: static server, console-error collection and
 * `relaunch()`; `installMocks` decides what `KiraApp` carries. */
export interface UiFixturesOptions {
  /** Playwright's own `BrowserContextOptions.timezoneId`. */
  readonly timezoneId?: string;
  /** Pins the boot-time clock (`page.clock`) for a deterministic weekday, then `resume()`s: only
   * which day `today` is gets pinned, time still passes. */
  readonly clockTime?: number | string | Date;
  /** Replaces the default 1440 x 960 window. Used by the presentation screenshots. */
  readonly viewport?: { readonly width: number; readonly height: number };
  /** Playwright's `deviceScaleFactor`; browser default when unset. */
  readonly deviceScaleFactor?: number;
  /** Playwright's `locale`; browser default when unset. */
  readonly locale?: string;
  /** Runs the app as on macOS where the driver's host is another system; the web run's browser
   * reports macOS by itself. */
  readonly mac?: boolean;
  /** Lets the native driver draw pictures of the window, as a look run does. */
  readonly pixels?: boolean;
  readonly prepare?: (page: Page) => Promise<void>;
}

export interface UiFixturesConfig<TExtra extends object, TOptions extends UiFixturesOptions> {
  readonly distDir: string;
  /** `UiFixturesOptions.mac` for every launch. */
  readonly mac?: boolean;
  /** Called, and must resolve, before `relaunch()`'s one navigation; returns `KiraApp`'s extra
   * fields beyond `window`. */
  readonly installMocks: (page: Page, options: TOptions | undefined) => Promise<TExtra>;
  /** The selector `relaunch()` waits for once the page has navigated. Defaults to
   *  `'[data-testid="status-bar"]'`. */
  readonly readySelector?: string;
  /** The view `kira-testhost` opens; the web run loads `distDir` instead. Defaults to `'app'`. */
  readonly view?: string;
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

const WINDOW = { width: 1440, height: 960 };

// Their budgets measure the page: an observer on every node added would be counted in them.
const MEASURING = new Set(['ui-timing', 'ui-heap']);

const fileSlug = (testInfo: TestInfo): string =>
  testInfo.titlePath.join('--').replace(/[^\w.-]+/g, '_');

/** `KIRA_UI_TRACE` names a directory: the backend calls of each launch, on either driver. */
async function writeCallTrace(page: Page, testInfo: TestInfo, launch: number): Promise<void> {
  const dir = process.env.KIRA_UI_TRACE;
  if (!dir) return;
  const matchers = matchersOf(page);
  const calls = matchers.flatMap((matcher) => matcher.trace());
  const misses = matchers.flatMap((matcher) => matcher.misses()).map((miss) => miss.channel);
  if (misses.length > 0) console.log(`no mock: ${testInfo.titlePath.join(' > ')}: ${misses}`);
  await mkdir(dir, { recursive: true });
  await writeFile(
    join(dir, `${fileSlug(testInfo)}.${launch}.json`),
    JSON.stringify({ calls, misses }),
  );
}

export function createUiFixtures<
  TExtra extends object,
  TOptions extends UiFixturesOptions = UiFixturesOptions,
>(config: UiFixturesConfig<TExtra, TOptions>) {
  const readySelector = config.readySelector ?? '[data-testid="status-bar"]';
  const view = config.view ?? 'app';

  type Test = KiraFixtures<TExtra, TOptions>;

  const web = base.extend<Test, KiraWorkerFixtures>({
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
        await writeCallTrace(current, testInfo, launches);
        const dir = process.env.KIRA_STYLE_PROBE;
        if (dir) {
          await dumpComputedStyles(current, join(dir, `${fileSlug(testInfo)}.${launches}.json`));
        }
        await current.close();
        current = undefined;
      };

      const launch = async (options?: TOptions): Promise<KiraApp<TExtra>> => {
        await closeCurrent();
        launches++;
        const page = await browser.newPage({
          timezoneId: options?.timezoneId,
          locale: options?.locale,
          // A look picture is as sharp as the host's window.
          deviceScaleFactor: options?.deviceScaleFactor ?? (LOOK_PICTURES ? 2 : undefined),
          viewport: options?.viewport,
        });
        const errors: string[] = [];
        registerWebErrors(page, errors);
        page.on('console', (msg) => {
          if (msg.type() !== 'error') return;
          consoleErrors.push(msg.text());
          errors.push(msg.text());
        });
        page.on('pageerror', (error) => errors.push(error.message));
        if (!options?.viewport) await page.setViewportSize(WINDOW);
        if (!MEASURING.has(testInfo.project.name)) await page.addInitScript(mirrorGridState);

        // Must land before the first navigation — same rule as installMocks below.
        if (options?.clockTime !== undefined) {
          await page.clock.install({ time: options.clockTime });
          await page.clock.resume();
        }

        await options?.prepare?.(page);
        if (LOOK_DIR) await lookFonts(page);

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
  if (!GPUI) return web;

  // No browser and no server: none of the fixtures below asks for either.
  return base.extend<Test, KiraWorkerFixtures & { testHost: () => TestHost }>({
    testHost: [
      // biome-ignore lint/correctness/noEmptyPattern: Playwright requires a literal destructuring pattern here, even with no fixture deps.
      async ({}, use) => {
        const command = process.env.KIRA_TESTHOST;
        if (!command) throw new Error('KIRA_TESTHOST is not set: run `bun run test:ui:gpui`');
        const flags = process.env.KIRA_UI_BLANK === '1' ? ['--blank'] : [];
        let host: TestHost | undefined;
        // One process per worker; one that died is replaced for the next test.
        await use(() => {
          if (!host || host.exited) host = startHost(command, flags);
          return host;
        });
        await host?.close();
      },
      { scope: 'worker' },
    ],

    uiServer: [
      // biome-ignore lint/correctness/noEmptyPattern: Playwright requires a literal destructuring pattern here, even with no fixture deps.
      async ({}, use) => {
        await use({ url: 'http://kira.gpui/', close: async () => {} });
      },
      { scope: 'worker' },
    ],

    // biome-ignore lint/correctness/noEmptyPattern: Playwright requires a literal destructuring pattern here, even with no fixture deps.
    consoleErrors: async ({}, use) => {
      await use([]);
    },

    relaunch: async ({ testHost, consoleErrors }, use, testInfo) => {
      let current: GpuiSession | undefined;
      let launches = 0;
      const failures: string[] = [];
      const closeCurrent = async (): Promise<void> => {
        if (!current) return;
        const session = current;
        current = undefined;
        await writeCallTrace(session.page as unknown as Page, testInfo, launches);
        failures.push(...(await session.close()));
      };

      const launch = async (options?: TOptions): Promise<KiraApp<TExtra>> => {
        await closeCurrent();
        launches++;
        const session = new GpuiSession(testHost(), consoleErrors, {
          blank: process.env.KIRA_UI_BLANK === '1',
        });
        current = session;
        useGpuiSession(session);
        const page = session.page as unknown as Page;
        await options?.prepare?.(page);
        const extra = await config.installMocks(page, options);
        await session.open({
          view,
          viewport: options?.viewport ?? WINDOW,
          now:
            options?.clockTime === undefined ? Date.now() : new Date(options.clockTime).getTime(),
          windowKey: 'main',
          timezone: options?.timezoneId,
          locale: options?.locale,
          mac: options?.mac ?? config.mac,
          pixels: options?.pixels ?? LOOK_PICTURES,
        });
        await session.page.waitForSelector(readySelector);
        return { window: page, ...extra } as KiraApp<TExtra>;
      };

      await use(launch);

      await closeCurrent();
      if (failures.length > 0) throw new Error(failures.join('\n'));
    },

    kira: async ({ relaunch }, use) => {
      await use(await relaunch());
    },
  }) as unknown as typeof web;
}
