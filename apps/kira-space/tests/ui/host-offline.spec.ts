import type { Page } from '@playwright/test';
import { expect, test } from './fixtures';
import { adeBoardSnapshot, adeFixture, openPlan, selectTask } from './support/adeV2';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';
import { emitWailsEvent } from './support/mockRuntime';

// UI half of adeflow TestHostOffline: the host picker of a new task, and what a host task shows
// while its host link is down. Contract host-offline.

const t = (id: string) => `[data-testid="${id}"]`;

type Host = { id: string; name: string; state: string } & Record<string, unknown>;
type Op = Record<string, unknown>;
const offline = contract<Host[]>('host-offline', 'HostsService.List#offline');
const blocked = contract<Op[]>('host-offline', 'HostsService.Ops#blocked');
const remoteHosts = contract<Host[]>('hosts', 'HostsService.List#remote');
const id = offline[0]?.id ?? '';
const named = offline[0]?.name ?? '';
const listIn = (state: string): Host[] => offline.map((h) => ({ ...h, state }));

// The fixture task T_bill runs in the host; its branch is the one the blocked push names.
const hosted = adeBoardSnapshot((b) => {
  const task = b.tasks.find((x) => x.id === 'T_bill');
  if (task) task.hostId = id;
});
const ops = (b: { codeRepoId: string; name: string }): Op[] =>
  blocked.map((o) => ({ ...o, repoId: b.codeRepoId, branch: b.name }));
const branch = adeFixture<{ branches: { id: string; codeRepoId: string; name: string }[] }>(
  'board',
).branches.find((b) => b.id === 'b_billdash') ?? { id: '', codeRepoId: '', name: '' };

const hostsControl = (list: Host[]) => [
  { channel: IPC.hostsList, response: list },
  { channel: IPC.hostsOps, response: ops(branch) },
];

async function openHostTask(relaunch: Parameters<typeof openPlan>[0], list: Host[]) {
  const app = await openPlan(relaunch, [hosted, ...hostsControl(list)]);
  return app;
}

async function openAgent(page: Page): Promise<void> {
  await emitWailsEvent(page, IPC.mobileOpenLaunch, {
    launch: adeFixture('launch'),
    taskId: 'T_bill',
    branchId: 'b_billdash',
  });
  await expect(page.locator(t('ade-tui-pane'))).toBeVisible();
}

test('contract: the picker lists Local and each host, and a down host is disabled', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, hostsControl(listIn('offline')));
  await page.locator(t('ade-add')).click();
  const picker = page.locator(t('host-picker'));
  await expect(picker).toHaveValue('');
  const option = page.locator(t(`host-picker-${named}`));
  await expect(option).toBeDisabled();
  await expect(option).toContainText('Host offline');
});

test('contract: the picker labels Local, a local-daemon host and a remote one', async ({
  relaunch,
}) => {
  const dockerLocal = { ...offline[0], id: 'h-local', name: 'local box', state: 'connected' };
  const dockerRemote = { ...remoteHosts[0], id: 'h-remote', name: 'far box' };
  const { window: page } = await openPlan(
    relaunch,
    hostsControl([dockerLocal as Host, dockerRemote as Host]),
  );
  await page.locator(t('ade-add')).click();
  await expect(page.locator(t('host-picker')).locator('option').first()).toHaveText('Local');
  await expect(page.locator(t('host-picker-local box'))).toHaveText('local box');
  await expect(page.locator(t('host-picker-far box'))).toHaveText('far box · remote');
});

test('contract: the task badge labels Local, a local-daemon host and a remote one', async ({
  relaunch,
}) => {
  const badge = (page: Page) => page.locator(t('host-badge'));
  const local = adeBoardSnapshot((b) => {
    const task = b.tasks.find((x) => x.id === 'T_bill');
    if (task) task.hostId = '';
  });
  const { window: first } = await openPlan(relaunch, [local, ...hostsControl(listIn('connected'))]);
  await selectTask(first, 'T_bill');
  await expect(badge(first)).toHaveText('Local');

  const { window: second } = await openPlan(relaunch, [
    hosted,
    ...hostsControl(listIn('connected')),
  ]);
  await expect(badge(second).first()).toHaveText(named);

  const remote = remoteHosts.map((h) => ({ ...h, id }));
  const { window: third } = await openPlan(relaunch, [hosted, ...hostsControl(remote)]);
  await expect(badge(third).first()).toHaveText(`${remote[0]?.name} · remote`);
});

test('contract: a host picked in the picker is sent with the new task', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, [
    ...hostsControl(listIn('stopped')),
    { channel: IPC.adeTaskCreateTask, response: adeFixture('task') },
  ]);
  await page.locator(t('ade-add')).click();
  await page.locator(t('ade-nw-title')).fill('Run in the host');
  await page.locator(t('host-picker')).selectOption(id);
  await expect(page.locator(t('host-picker-hint'))).toContainText('starts when the task runs');
  await page.locator(t('ade-nw-add')).click();
  await expect.poll(() => calls(control, IPC.adeTaskCreateTask)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskCreateTask)[0]?.args).toMatchObject({ hostId: id });
});

test('the picker is hidden without hosts and locked to Local for an orchestrator', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, [{ channel: IPC.hostsList, response: [] }]);
  await page.locator(t('ade-add')).click();
  await expect(page.locator(t('host-picker'))).toHaveCount(0);

  const { window: second } = await openPlan(relaunch, hostsControl(listIn('connected')));
  await second.locator(t('ade-add')).click();
  await second.locator(t('ade-nw-kind-orchestrator')).click();
  await expect(second.locator(t('host-picker'))).toBeDisabled();
  await expect(second.locator(t('host-picker-hint'))).toContainText('Orchestrator runs locally.');
});

test('contract: an offline host shows a banner over the agent and turns its terminal read-only', async ({
  relaunch,
}) => {
  const { window: page } = await openHostTask(relaunch, listIn('connected'));
  await selectTask(page, 'T_bill');
  await page.locator(t('ade-panel-tab-sessions')).click();
  await openAgent(page);
  const terminal = page.locator(t('repo-terminal-host'));
  await expect(page.locator(t('host-offline-banner'))).toHaveCount(0);
  await expect(terminal).toBeVisible();
  await expect(page.locator('[data-readonly="false"]')).toHaveCount(1);

  await emitWailsEvent(page, IPC.hostsChanged, listIn('reconnecting'));
  const banner = page.locator(t('host-offline-banner'));
  await expect(banner).toHaveAttribute('data-host-state', 'reconnecting');
  await expect(banner).toContainText(`Reconnecting to host ${named}`);

  await emitWailsEvent(page, IPC.hostsChanged, offline);
  await expect(banner).toHaveAttribute('data-host-state', 'offline');
  await expect(banner).toContainText(`Host ${named} is offline`);
  await expect(terminal).toBeVisible();
  await expect(page.locator('[data-readonly="true"]')).toHaveAttribute('inert', '');

  await emitWailsEvent(page, IPC.hostsChanged, listIn('connected'));
  await expect(banner).toHaveCount(0);
  await expect(page.locator('[data-readonly="false"]')).not.toHaveAttribute('inert', '');
});

test('contract: git and file panes of a host task are read-only; a blocked op shows with its reason', async ({
  relaunch,
}) => {
  const { window: page } = await openHostTask(relaunch, offline);
  await selectTask(page, 'T_bill');
  await page.locator(`[data-testid="ade-task-branch"][data-branch-id="b_billdash"]`).click();
  await expect(page.locator(t('ade-branch-details'))).toBeVisible();
  await expect(page.locator(t('host-pane-notice'))).toContainText(
    `${named} is offline. Read-only.`,
  );
  const op = page.locator(t('host-op'));
  await expect(op).toHaveAttribute('data-state', 'blocked');
  await expect(op).toContainText('push');
  await expect(page.locator(t('host-op-queued'))).toHaveText('Queued while offline');
  await expect(page.locator(t('host-op-reason'))).toContainText('non-fast-forward');

  await emitWailsEvent(page, IPC.hostsChanged, listIn('connected'));
  await expect(page.locator(t('host-pane-notice'))).toContainText(`live in ${named}`);
});
