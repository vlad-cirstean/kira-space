import { resolve } from 'node:path';
import type { Page } from '@playwright/test';
import {
  createUiFixtures,
  type Relaunch as RelaunchOf,
  type UiFixturesOptions,
} from '@workbench/testing/ui/fixtures';
import {
  installMockStream,
  type MockStreamHandle,
  type StudioPortSnapshot,
} from './studio/support/mockStream';
import { mergeBootSnapshots } from './support/bootSnapshots';
import { type GitStreamMockArgs, installGitStreamMockOnInit } from './support/gitStreamMock';
import { type ControlMockHandle, installControlMocks } from './support/mockRuntime';
import type { ControlSnapshot } from './support/types';

const DIST_DIR = resolve(__dirname, '../../frontend/dist');

interface KiraAppExtra {
  control: ControlMockHandle;
  stream: MockStreamHandle;
}

export type KiraApp = { window: Page } & KiraAppExtra;

export interface RelaunchOptions extends UiFixturesOptions {
  control?: readonly ControlSnapshot[];
  stream?: readonly StudioPortSnapshot[];
  /**
   * Set only when boot opens the git transport; installed via `installGitStreamMockOnInit` before
   * `relaunch()`.
   */
  gitStream?: GitStreamMockArgs;
  storage?: Readonly<Record<string, string>>;
}

export const AGENT_PANEL_ON = { 'kira.ade.review.agentPanel': 'true' } as const;

export type Relaunch = RelaunchOf<KiraAppExtra, RelaunchOptions>;

const installMocks = async (page: Page, options?: RelaunchOptions): Promise<KiraAppExtra> => {
  const control = await installControlMocks(page, mergeBootSnapshots(options?.control ?? []));
  const stream = await installMockStream(page, options?.stream ?? []);
  if (options?.storage) {
    await page.addInitScript((entries: Record<string, string>) => {
      for (const [key, value] of Object.entries(entries)) localStorage.setItem(key, value);
    }, options.storage);
  }
  if (options?.gitStream) {
    await installGitStreamMockOnInit(page, options.gitStream);
  }
  return { control, stream };
};

export const test = createUiFixtures<KiraAppExtra, RelaunchOptions>({
  distDir: DIST_DIR,
  installMocks,
});

/**
 * The merged app boots into its first module; a spec opening a window kind directly navigates on
 * its own.
 */
export const studioTest = test.extend<{ relaunch: Relaunch }>({
  relaunch: async ({ relaunch }, use) => {
    await use(async (options) => {
      const app = await relaunch(options);
      await app.window.locator('[data-testid="mode-tab"][data-mode="studio"]').click();
      return app;
    });
  },
});

export const apiTest = test.extend<{ relaunch: Relaunch }>({
  relaunch: async ({ relaunch }, use) => {
    await use(async (options) => {
      const app = await relaunch(options);
      await app.window.locator('[data-testid="mode-tab"][data-mode="api"]').click();
      return app;
    });
  },
});

export const reviewTest = createUiFixtures<KiraAppExtra, RelaunchOptions>({
  distDir: DIST_DIR,
  installMocks,
  readySelector: '[data-testid="ade-review-window"]',
});

export const filesTest = createUiFixtures<KiraAppExtra, RelaunchOptions>({
  distDir: DIST_DIR,
  installMocks,
  readySelector: '[data-testid="opened-files-window"]',
});

export const taskFilesWindowTest = createUiFixtures<KiraAppExtra, RelaunchOptions>({
  distDir: DIST_DIR,
  installMocks,
  readySelector: '[data-testid="ade-files-window"]',
});

export const configSyncReviewTest = createUiFixtures<KiraAppExtra, RelaunchOptions>({
  distDir: DIST_DIR,
  installMocks,
  readySelector: '[data-testid="config-sync-window"]',
});

export { expect } from '@playwright/test';
