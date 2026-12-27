import { mkdir, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { test as base, type Page, type TestInfo } from '@playwright/test';
import { selectExpect } from './driver/expect.ts';
import { GpuiSession } from './driver/gpui.ts';
import { gpuiExpect, useGpuiSession } from './driver/gpuiExpect.ts';
import { startHost, type TestHost } from './driver/host.ts';
import { matchersOf } from './driver/ops.ts';
import { LOOK_DIR } from './look.ts';

selectExpect(gpuiExpect);

/** Shared frame of the app's `tests/ui/fixtures.ts`: the test host, console-error collection and
 * `relaunch()`; `installMocks` decides what `KiraApp` carries. */
export interface UiFixturesOptions {
  readonly timezoneId?: string;
  /** Pins the boot-time clock for a deterministic weekday: only which day `today` is gets pinned,
   * time still passes. */
  readonly clockTime?: number | string | Date;
  /** Replaces the default 1440 x 960 window. Used by the presentation screenshots. */
  readonly viewport?: { readonly width: number; readonly height: number };
  readonly deviceScaleFactor?: number;
  readonly locale?: string;
  /** Runs the app as on macOS where the host is another system. */
  readonly mac?: boolean;
  /** Lets the driver draw pictures of the window, as a look run does. */
  readonly pixels?: boolean;
  readonly prepare?: (page: Page) => Promise<void>;
}

export interface UiFixturesConfig<TExtra extends object, TOptions extends UiFixturesOptions> {
  /** `UiFixturesOptions.mac` for every launch. */
  readonly mac?: boolean;
  /** Called, and must resolve, before the app opens; returns `KiraApp`'s extra fields beyond
   * `window`. */
  readonly installMocks: (page: Page, options: TOptions | undefined) => Promise<TExtra>;
  /** The selector `relaunch()` waits for once the app has opened. Defaults to
   *  `'[data-testid="status-bar"]'`. */
  readonly readySelector?: string;
  /** The view `kira-testhost` opens. Defaults to `'app'`. */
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
  testHost: () => TestHost;
  /** The address the app is opened at; no server stands behind it. */
  uiServer: { url: string };
}

const WINDOW = { width: 1440, height: 960 };

const fileSlug = (testInfo: TestInfo): string =>
  testInfo.titlePath.join('--').replace(/[^\w.-]+/g, '_');

/** `KIRA_UI_TRACE` names a directory: the backend calls of each launch. */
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

  return base.extend<KiraFixtures<TExtra, TOptions>, KiraWorkerFixtures>({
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
        await use({ url: 'http://kira.gpui/' });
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
          pixels: options?.pixels ?? LOOK_DIR !== undefined,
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
  });
}
