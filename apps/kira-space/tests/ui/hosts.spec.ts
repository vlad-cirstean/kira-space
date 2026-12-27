import { expect, type Relaunch, settle, test, type UiPage } from './fixtures';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';
import { emitEvent } from './support/mockRuntime';

// UI half of adeflow TestHostsService and TestHostStopAll: Settings Hosts pane, title-bar
// indicator, per-host actions. Contract hosts.

const t = (id: string) => `[data-testid="${id}"]`;

type Host = { id: string; name: string; state: string } & Record<string, unknown>;
const absent = contract<Host[]>('hosts', 'HostsService.List#absent');
const connected = contract<Host[]>('hosts', 'HostsService.List#connected');
const stopped = contract<Host[]>('hosts', 'HostsService.List#stopped');
const failed = contract<Host[]>('hosts', 'HostsService.List#error');
const id = connected[0]?.id ?? '';

const withHosts = (list: Host[], refused: string[] = []) => [
  { channel: IPC.hostsList, response: list },
  refused.includes(IPC.hostsStart)
    ? { channel: IPC.hostsStart, error: { code: 'invalid', message: 'The image has no git.' } }
    : { channel: IPC.hostsStart, response: null },
  refused.includes(IPC.hostsStop)
    ? { channel: IPC.hostsStop, error: { code: 'invalid', message: 'The engine is down.' } }
    : { channel: IPC.hostsStop, response: null },
  { channel: IPC.hostsRemove, response: null },
  { channel: IPC.workAskStopAll, response: null },
  { channel: IPC.hostsAdd, response: absent[0] },
  { channel: IPC.hostsUpdate, response: stopped[0] },
];

async function openPane(relaunch: Relaunch, list: Host[], refused: string[] = []) {
  const { window: page, control: handle } = await relaunch({ control: withHosts(list, refused) });
  await emitEvent(page, IPC.openSettings, undefined);
  await page.locator(t('settings-dialog')).waitFor();
  await page.locator(t('settings-section-Hosts')).click();
  return { page, handle };
}

type Handle = Awaited<ReturnType<typeof openPane>>['handle'];

// The one call sent on `channel`, once it lands.
async function sent(handle: Handle, channel: string) {
  await expect.poll(() => calls(handle, channel)).toHaveLength(1);
  return JSON.stringify(calls(handle, channel)[0]?.args);
}

const act = async (page: UiPage, action: string) => {
  await page.locator(t(`host-menu-${id}`)).click();
  await page.locator(t(`host-action-${action}`)).click();
};

test('contract: the pane lists each host with its state', async ({ relaunch }) => {
  const { page } = await openPane(relaunch, connected);
  await expect(page.locator(t(`host-row-${id}`))).toBeVisible();
  await expect(page.locator(t('host-name'))).toHaveText('build box');
  await expect(page.locator(t('host-state'))).toHaveAttribute('data-host-state', 'connected');
  await expect(page.locator(t('host-runner'))).toHaveText('dev');
});

test('contract: a pushed list updates the row', async ({ relaunch }) => {
  const { page } = await openPane(relaunch, absent);
  await expect(page.locator(t('host-state'))).toHaveAttribute('data-host-state', 'absent');
  await emitEvent(page, IPC.hostsChanged, stopped);
  await expect(page.locator(t('host-name'))).toHaveText('ci box');
  await expect(page.locator(t('host-state'))).toHaveAttribute('data-host-state', 'stopped');
});

test('contract: an empty list shows the empty state', async ({ relaunch }) => {
  const { page } = await openPane(relaunch, []);
  await expect(page.locator(t('hosts-empty'))).toBeVisible();
});

test('contract: Start sends the host id', async ({ relaunch }) => {
  const { page, handle } = await openPane(relaunch, stopped);
  await act(page, 'start');
  expect(await sent(handle, IPC.hostsStart)).toBe(JSON.stringify({ id }));
});

test('contract: Stop asks first, then sends the host id', async ({ relaunch }) => {
  const { page, handle } = await openPane(relaunch, connected);
  await act(page, 'stop');
  await expect(page.locator(t('confirm-dialog'))).toBeVisible();
  expect(calls(handle, IPC.hostsStop)).toHaveLength(0);
  await page.locator(t('confirm-dialog-confirm')).click();
  await expect.poll(() => calls(handle, IPC.hostsStop)).toHaveLength(1);
});

test('contract: a host in error can be stopped', async ({ relaunch }) => {
  const { page, handle } = await openPane(relaunch, failed);
  await expect(page.locator(t('host-state'))).toHaveAttribute('data-host-state', 'error');
  await act(page, 'stop');
  await page.locator(t('confirm-dialog-confirm')).click();
  expect(await sent(handle, IPC.hostsStop)).toBe(JSON.stringify({ id: failed[0]?.id }));
});

test('contract: a refused action names the host and the next action clears it', async ({
  relaunch,
}) => {
  const { page } = await openPane(relaunch, failed, [IPC.hostsStart, IPC.hostsStop]);
  const alert = page.locator(t('hosts-pane-error'));
  await page.locator(t(`host-menu-${failed[0]?.id}`)).click();
  await page.locator(t('host-action-start')).click();
  await expect(alert).toHaveText('“broken box”: The image has no git.');
  await page.locator(t(`host-menu-${failed[0]?.id}`)).click();
  await page.locator(t('host-action-stop')).click();
  await page.locator(t('confirm-dialog-confirm')).click();
  await expect(alert).toHaveText('“broken box”: The engine is down.');
});

test('contract: Stop work asks to stop all work on that host', async ({ relaunch }) => {
  const { page, handle } = await openPane(relaunch, connected);
  await act(page, 'stop-work');
  expect(await sent(handle, IPC.workAskStopAll)).toBe(JSON.stringify({ host: id }));
});

test('contract: Remove asks first, then sends the host id', async ({ relaunch }) => {
  const { page, handle } = await openPane(relaunch, stopped);
  await act(page, 'remove');
  await page.locator(t('confirm-dialog-confirm')).click();
  expect(await sent(handle, IPC.hostsRemove)).toBe(JSON.stringify({ id }));
});

test('contract: Edit saves the new name', async ({ relaunch }) => {
  const { page, handle } = await openPane(relaunch, absent);
  await act(page, 'edit');
  await page.locator(t('host-edit-name')).fill('ci box');
  await page.locator(t('host-edit-save')).click();
  expect(await sent(handle, IPC.hostsUpdate)).toContain('ci box');
});

test('contract: Add sends the new host', async ({ relaunch }) => {
  const { page, handle } = await openPane(relaunch, []);
  await page.locator(t('hosts-add')).click();
  await page.locator(t('host-edit-name')).fill('build box');
  await page.locator(t('host-edit-save')).click();
  expect(await sent(handle, IPC.hostsAdd)).toContain('build box');
});

test('contract: the title-bar indicator lists hosts and opens the pane', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: withHosts(connected) });
  await page.locator(t('host-indicator')).click();
  await expect(page.locator(t(`host-indicator-row-${id}`))).toContainText('build box');
  await page.locator(t('host-indicator-settings')).click();
  await expect(page.locator(t('settings-dialog'))).toBeVisible();
  await expect(page.locator(t('hosts-table'))).toBeVisible();
});

test('a second click on the indicator closes its popover', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: withHosts(connected) });
  const indicator = page.locator(t('host-indicator'));
  await indicator.click();
  await expect(page.locator(t('host-indicator-menu'))).toBeVisible();
  await indicator.click();
  await settle(page, 'a reopen would draw in the next frame');
  await expect(page.locator(t('host-indicator-menu'))).toHaveCount(0);
});

test('a press outside the indicator popover closes it and reaches what is under', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: withHosts(connected) });
  await page.locator(t('host-indicator')).click();
  await expect(page.locator(t('host-indicator-menu'))).toBeVisible();
  const tab = page.locator(`${t('mode-tab')}[data-mode="automations"]`);
  await tab.click();
  await expect(page.locator(t('host-indicator-menu'))).toHaveCount(0);
  await expect(tab).toHaveAttribute('aria-pressed', 'true');
});

for (const button of ['right', 'middle'] as const) {
  test(`a ${button} press outside the indicator popover closes it`, async ({ relaunch }) => {
    const { window: page } = await relaunch({ control: withHosts(connected) });
    await page.locator(t('host-indicator')).click();
    await expect(page.locator(t('host-indicator-menu'))).toBeVisible();
    await page.locator(`${t('mode-tab')}[data-mode="automations"]`).click({ button });
    await expect(page.locator(t('host-indicator-menu'))).toHaveCount(0);
  });
}
