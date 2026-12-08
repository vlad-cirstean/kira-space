import type { Page } from '@playwright/test';
import { expect, test } from './fixtures';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';
import { emitWailsEvent } from './support/mockRuntime';
import type { ControlSnapshot } from './support/types';

// UI half of adeflow TestHostsService and TestHostStopAll: Settings Hosts pane, title-bar
// indicator, per-host actions. Contract hosts.

const t = (id: string) => `[data-testid="${id}"]`;

type Host = { id: string; name: string; state: string } & Record<string, unknown>;
const absent = contract<Host[]>('hosts', 'HostsService.List#absent');
const connected = contract<Host[]>('hosts', 'HostsService.List#connected');
const stopped = contract<Host[]>('hosts', 'HostsService.List#stopped');
const id = connected[0]?.id ?? '';

const withHosts = (list: Host[]): ControlSnapshot[] => [
  { channel: IPC.hostsList, response: list },
  { channel: IPC.hostsStart, response: null },
  { channel: IPC.hostsStop, response: null },
  { channel: IPC.hostsRemove, response: null },
  { channel: IPC.hostsAdd, response: absent[0] },
  { channel: IPC.hostsUpdate, response: stopped[0] },
];

async function openPane(
  relaunch: (o: { control: ControlSnapshot[] }) => Promise<{
    window: Page;
    control: { log(): { channel: string; args?: unknown }[] };
  }>,
  list: Host[],
) {
  const { window: page, control: handle } = await relaunch({ control: withHosts(list) });
  await emitWailsEvent(page, IPC.openSettings, undefined);
  await page.locator(t('settings-dialog')).waitFor();
  await page.locator(t('settings-section-Hosts')).click();
  return { page, handle };
}

const act = async (page: Page, action: string) => {
  await page.locator(t(`host-menu-${id}`)).click();
  await page.locator(t(`host-action-${action}`)).click();
};

test('contract: the pane lists each host with its state', async ({ relaunch }) => {
  const { page } = await openPane(relaunch, connected);
  await expect(page.locator(t(`host-row-${id}`))).toBeVisible();
  await expect(page.locator(t('host-name'))).toHaveText('build box');
  await expect(page.locator(t('host-state'))).toHaveAttribute('data-state', 'connected');
  await expect(page.locator(t('host-runner'))).toHaveText('dev');
});

test('contract: a pushed list updates the row', async ({ relaunch }) => {
  const { page } = await openPane(relaunch, absent);
  await expect(page.locator(t('host-state'))).toHaveAttribute('data-state', 'absent');
  await emitWailsEvent(page, IPC.hostsChanged, stopped);
  await expect(page.locator(t('host-name'))).toHaveText('ci box');
  await expect(page.locator(t('host-state'))).toHaveAttribute('data-state', 'stopped');
});

test('contract: an empty list shows the empty state', async ({ relaunch }) => {
  const { page } = await openPane(relaunch, []);
  await expect(page.locator(t('hosts-empty'))).toBeVisible();
});

test('contract: Start sends the host id', async ({ relaunch }) => {
  const { page, handle } = await openPane(relaunch, stopped);
  await act(page, 'start');
  await expect.poll(() => calls(handle, IPC.hostsStart)).toHaveLength(1);
  expect(calls(handle, IPC.hostsStart)[0]?.args).toEqual({ id });
});

test('contract: Stop asks first, then sends the host id', async ({ relaunch }) => {
  const { page, handle } = await openPane(relaunch, connected);
  await act(page, 'stop');
  await expect(page.locator(t('confirm-dialog'))).toBeVisible();
  expect(calls(handle, IPC.hostsStop)).toHaveLength(0);
  await page.locator(t('confirm-dialog-confirm')).click();
  await expect.poll(() => calls(handle, IPC.hostsStop)).toHaveLength(1);
});

test('contract: Stop work asks to stop all work on that host', async ({ relaunch }) => {
  const { page, handle } = await openPane(relaunch, connected);
  await act(page, 'stop-work');
  await expect.poll(() => calls(handle, IPC.workAskStopAll)).toHaveLength(1);
  expect(calls(handle, IPC.workAskStopAll)[0]?.args).toEqual({ host: id });
});

test('contract: Remove asks first, then sends the host id', async ({ relaunch }) => {
  const { page, handle } = await openPane(relaunch, stopped);
  await act(page, 'remove');
  await page.locator(t('confirm-dialog-confirm')).click();
  await expect.poll(() => calls(handle, IPC.hostsRemove)).toHaveLength(1);
  expect(calls(handle, IPC.hostsRemove)[0]?.args).toEqual({ id });
});

test('contract: Edit saves the new name', async ({ relaunch }) => {
  const { page, handle } = await openPane(relaunch, absent);
  await act(page, 'edit');
  await page.locator(t('host-edit-name')).fill('ci box');
  await page.locator(t('host-edit-save')).click();
  await expect.poll(() => calls(handle, IPC.hostsUpdate)).toHaveLength(1);
  expect(JSON.stringify(calls(handle, IPC.hostsUpdate)[0]?.args)).toContain('ci box');
});

test('contract: Add sends the new host', async ({ relaunch }) => {
  const { page, handle } = await openPane(relaunch, []);
  await page.locator(t('hosts-add')).click();
  await page.locator(t('host-edit-name')).fill('build box');
  await page.locator(t('host-edit-save')).click();
  await expect.poll(() => calls(handle, IPC.hostsAdd)).toHaveLength(1);
  expect(JSON.stringify(calls(handle, IPC.hostsAdd)[0]?.args)).toContain('build box');
});

test('contract: the title-bar indicator lists hosts and opens the pane', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: withHosts(connected) });
  await page.locator(t('host-indicator')).click();
  await expect(page.locator(t(`host-indicator-row-${id}`))).toContainText('build box');
  await page.locator(t('host-indicator-settings')).click();
  await expect(page.locator(t('settings-dialog'))).toBeVisible();
  await expect(page.locator(t('hosts-table'))).toBeVisible();
});
