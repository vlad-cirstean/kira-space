import { resolve } from 'node:path';
import type { UiPage } from '@workbench/testing/ui/driver/api';
import { createUiFixtures } from '@workbench/testing/ui/fixtures';
import type { RelaunchOptions } from '../fixtures';
import { mergeBootSnapshots } from './bootSnapshots';
import { contract } from './contract';
import { IPC } from './ipcChannels';
import { type ControlMockHandle, installControlMocks } from './mockRuntime';
import type { ControlSnapshot } from './types';

// A capture popup is ready once its root renders; it has no status bar. installMocks reduces
// fixtures.ts's.
const DIST_DIR = resolve(__dirname, '../../../frontend/dist');

const installMocks = async (
  page: UiPage,
  options?: RelaunchOptions,
): Promise<{ control: ControlMockHandle }> => ({
  control: await installControlMocks(page, mergeBootSnapshots(options?.control ?? [])),
});

export const captureTest = createUiFixtures<{ control: ControlMockHandle }, RelaunchOptions>({
  distDir: DIST_DIR,
  // The specs claim the Mac's chords, which the web run's browser reports.
  mac: true,
  installMocks,
  readySelector: '[data-testid="capture-window"]',
});

export const t = (id: string) => `[data-testid="${id}"]`;

export interface Item {
  id: string;
  kind: string;
  text: string;
  truncated: boolean;
  label: string;
  title: string;
}

export const changeRequestItem = contract<Item>(
  'capture',
  'CaptureService.WindowItem#changeRequest',
);
export const issueItem = contract<Item>('capture', 'CaptureService.WindowItem#issue');
export const githubIssueItem = contract<Item>(
  'link-intake',
  'CaptureService.WindowItem#githubIssue',
);
export const githubIssueResult = contract<Record<string, unknown>>(
  'link-intake',
  'CaptureService.Confirm#githubIssue',
);
export const githubIssueConfirmArgs = contract<Record<string, unknown>>(
  'link-intake',
  'args:CaptureService.Confirm#githubIssue',
);
export const readyArgs = contract<Record<string, unknown>>(
  'link-intake',
  'args:CaptureService.Ready',
);
export const textItem = contract<Item>('capture', 'CaptureService.WindowItem#text');
export const emptyItem = contract<Item>('capture', 'CaptureService.WindowItem#empty');
export const laterResult = contract<Record<string, unknown>>(
  'capture',
  'CaptureService.Confirm#later',
);
export const noBranchResult = contract<Record<string, unknown>>(
  'capture',
  'CaptureService.Confirm#noBranch',
);
export const failedStatus = contract<Record<string, unknown>>(
  'capture',
  'CaptureService.Status#failed',
);
export const requestedStatus = contract<Record<string, unknown>>(
  'capture',
  'CaptureService.Status#requested',
);
export const offStatus = contract<Record<string, unknown>>('capture', 'CaptureService.Status#off');

export function captureControl(
  item: Item,
  extra: readonly ControlSnapshot[] = [],
): ControlSnapshot[] {
  return [{ channel: IPC.captureWindowItem, response: item }, ...extra];
}

export const calls = (control: ControlMockHandle, channel: string) =>
  control.log().filter((e) => e.channel === channel);

/** A contract args object without its masked (`<masked>` hydrates to '') fields. */
export const unmasked = (args: Record<string, unknown>) =>
  Object.fromEntries(Object.entries(args).filter(([, v]) => v !== ''));
