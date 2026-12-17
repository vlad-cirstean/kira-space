import type { Locator, Page } from '@playwright/test';
import { expect, test } from './fixtures';
import { adeBoard, adeFixture, archivedTaskFx, openPlan, selectTask } from './support/adeV2';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';

// The task plus on the Sessions tab bar: a terminal or an agent session. Contract ade-adhoc.
// Backend half: adeflow TestAdHocSession, TestOneOrchestratorPerTask. The Sandbox submenu is the
// owner's one setting per task (contract ade-task-sandbox, backend half: adeflow
// TestAgentSpawnTaskSandbox); the phone has none.

const t = (id: string) => `[data-testid="${id}"]`;
const item = (id: string) => t(`menu-item-ade-task-launch-${id}`);
const card = (id: string) => `[data-testid="ade-card"][data-task-id="${id}"]`;
const bar = (): string => `${t('ade-session-bar-row')} ${t('ade-task-launch')}`;

/** Opens the task panel's Sessions tab and returns its plus. */
async function plusOf(page: Page, id: string): Promise<Locator> {
  await selectTask(page, id);
  await page.locator(t('ade-panel-tab-sessions')).click();
  return page.locator(bar());
}

async function openMenu(page: Page, id: string): Promise<void> {
  await (await plusOf(page, id)).click();
  await expect(page.locator(t('context-menu'))).toBeInViewport();
}

const launch = {
  ...contract<Record<string, unknown>>('ade-adhoc', 'AdeTaskService.StartAdHoc'),
  ...adeFixture<Record<string, unknown>>('launch'),
};

test('one worktree: Terminal opens a shell there', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch);
  await openMenu(page, 'T_cart');
  await expect(page.locator(item('terminal-b_cart'))).not.toHaveAttribute('aria-describedby');
  await expect(page.locator(item('agent-b_cart'))).not.toHaveAttribute('aria-describedby');
  await page.locator(item('terminal-b_cart')).click();
  await expect.poll(() => calls(control, IPC.terminalOpen)).toHaveLength(1);
  expect(calls(control, IPC.terminalOpen)[0]?.args).toMatchObject({
    cwd: '~/kira-space-wts/web-app/cart-flaky',
    launchKind: 'shell',
  });
  await expect(
    page.locator('[data-testid="tab-strip-wrapper"] [data-testid="tab"][data-tab-kind="terminal"]'),
  ).toBeVisible();
  expect(calls(control, IPC.adeTaskStartAdHoc)).toHaveLength(0);
});

test('Agent session starts with no message and opens in the branch panel', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskStartAdHoc, response: launch },
  ]);
  await openMenu(page, 'T_cart');
  await page.locator(item('agent-b_cart')).click();
  await expect.poll(() => calls(control, IPC.adeTaskStartAdHoc)).toHaveLength(1);
  const sent = calls(control, IPC.adeTaskStartAdHoc)[0]?.args as Record<string, unknown>;
  expect(sent).toEqual({ branchId: 'b_cart', provider: '' });
  expect(Object.keys(sent)).toEqual(
    Object.keys(contract<Record<string, unknown>>('ade-adhoc', 'args:AdeTaskService.StartAdHoc')),
  );
  await expect.poll(() => calls(control, IPC.terminalOpen)).toHaveLength(1);
  expect(calls(control, IPC.terminalOpen)[0]?.args).toMatchObject({
    launchKind: 'agent',
    command: launch.command,
  });
  await expect(page.locator(t('ade-sessions-tab'))).toBeVisible();
});

test('several worktrees: grouped items, one per branch, and a busy one says why', async ({
  relaunch,
}) => {
  const board = adeBoard((b) => {
    const br = b.branches.find((x) => x.id === 'b_authcb');
    if (br) br.worktree = '';
  });
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: board },
  ]);
  await openMenu(page, 'T_auth');
  for (const id of ['b_auth', 'b_authui', 'b_authcb']) {
    await expect(page.locator(item(`terminal-${id}`))).toBeVisible();
    await expect(page.locator(item(`agent-${id}`))).toBeVisible();
  }
  await expect(page.locator(item('agent-b_auth'))).toContainText('Session open');
  await expect(page.locator(item('agent-b_auth'))).toHaveAttribute('data-disabled', '');
  await expect(page.locator(item('agent-b_authcb'))).not.toHaveAttribute('data-disabled', '');
  await expect(page.locator(item('agent-b_authcb'))).not.toContainText('No worktree yet');
  await expect(page.locator(item('terminal-b_authcb'))).toContainText('No worktree yet');
  await expect(page.locator(item('terminal-b_auth'))).not.toHaveAttribute('data-disabled', '');
  await page.locator(item('agent-b_authui')).click();
  await expect.poll(() => calls(control, IPC.adeTaskStartAdHoc)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskStartAdHoc)[0]?.args).toEqual({
    branchId: 'b_authui',
    provider: '',
  });
});

test('a running orchestrator disables the agent item on the other branches', async ({
  relaunch,
}) => {
  const board = adeBoard((b) => {
    const task = b.tasks.find((x) => x.id === 'T_auth');
    if (task) task.orchestrator = { state: 'live', waiting: 0 };
  });
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: board },
  ]);
  await openMenu(page, 'T_auth');
  await expect(page.locator(item('agent-b_auth'))).toContainText('Session open');
  await expect(page.locator(item('agent-b_authui'))).toContainText('Orchestrator running');
  await expect(page.locator(item('agent-b_authui'))).toHaveAttribute('data-disabled', '');
  await expect(page.locator(item('terminal-b_authui'))).not.toHaveAttribute('data-disabled', '');
});

test('a disabled item explains itself on hover, like the Runs menu', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await openMenu(page, 'T_auth');
  await expect(page.locator(bar())).toHaveAttribute('aria-haspopup', 'menu');
  await page.locator(item('agent-b_auth')).hover();
  await expect(page.getByRole('tooltip')).toContainText('Session open');
});

test('setup states disable only the agent item', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await openMenu(page, 'T_search');
  await expect(page.locator(item('agent-b_searchui'))).toContainText('Setup failed');
  await expect(page.locator(item('terminal-b_searchui'))).not.toHaveAttribute('data-disabled', '');
  await page.keyboard.press('Escape');
  await openMenu(page, 'T_push');
  await expect(page.locator(item('agent-b_push'))).toContainText('Preparing worktree');
});

test('a refusal lands in the panel action error', async ({ relaunch }) => {
  const refusal = JSON.parse(
    contract<string>('ade-adhoc', 'error:AdeTaskService.StartAdHoc#open'),
  ) as { code: string; message: string };
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskStartAdHoc, error: refusal },
  ]);
  await openMenu(page, 'T_cart');
  await page.locator(item('agent-b_cart')).click();
  await expect.poll(() => calls(control, IPC.adeTaskStartAdHoc)).toHaveLength(1);
  const text = 'a session is already open on feat/api-adhoc';
  await expect(page.getByTestId('ade-panel-action-error')).toContainText(text);
  await expect(page.locator('[data-sonner-toast]')).toContainText(text);
  expect(calls(control, IPC.terminalOpen)).toHaveLength(0);
});

test('no card in the plan has a plus', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await expect(page.locator(card('T_cart'))).toBeVisible();
  await expect(page.locator(`${t('ade-card')} ${t('ade-task-launch')}`)).toHaveCount(0);
});

test('the Sessions tab bar has a plus even with no session, scoped to its branch', async ({
  relaunch,
}) => {
  const fx = adeFixture<{ sessions: { taskId: string }[] }>('sessions');
  const { window: page, control } = await openPlan(relaunch, [
    {
      channel: IPC.adeTaskSessions,
      response: { ...fx, sessions: fx.sessions.filter((s) => s.taskId !== 'T_cart') },
    },
  ]);
  const plus = await plusOf(page, 'T_cart');
  await expect(plus).toBeVisible();
  await plus.click();
  await page.locator(item('agent-b_cart')).click();
  await expect.poll(() => calls(control, IPC.adeTaskStartAdHoc)).toHaveLength(1);
});

test('an archived task panel has no plus', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskArchivedTask, response: archivedTaskFx() },
  ]);
  await page.locator(t('ade-archived-find')).click();
  await page.locator(t('ade-archived-find-option-H_1')).click();
  await page.locator(t('ade-panel-tab-sessions')).click();
  await expect(page.locator(t('ade-sessions-tab'))).toBeVisible();
  await expect(page.locator(`${t('ade-sessions-tab')} ${t('ade-task-launch')}`)).toHaveCount(0);
});

/** Moves the pointer to the centre of `id` in steps, as a hand does. */
async function pointAt(page: Page, id: string): Promise<void> {
  const box = await page.locator(item(id)).boundingBox();
  if (!box) throw new Error(`${id} has no box`);
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2, { steps: 8 });
}

/** Opens the Sandbox submenu and steps the pointer onto a child, first into the submenu's top row
 * so the path stays inside the submenu's grace area, then down to the child. */
async function pickSandbox(page: Page, id: string): Promise<void> {
  await page.locator(item('sandbox')).click();
  await pointAt(page, 'sandbox-off');
  await pointAt(page, id);
  await page.locator(item(id)).click();
}

test('the Sandbox submenu saves the task setting through UpdateTask', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch);
  await openMenu(page, 'T_cart');
  await page.locator(item('sandbox')).click();
  await expect(page.locator(item('sandbox-harden'))).toHaveAttribute('data-disabled', '');
  await pickSandbox(page, 'sandbox-write');
  await expect.poll(() => calls(control, IPC.adeTaskUpdateTask)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskUpdateTask)[0]?.args).toMatchObject({
    taskId: 'T_cart',
    patch: { sandbox: { access: 'write', harden: false, network: 'on', hosts: [] } },
  });
});

test('Harden saves the same patch the backend flow pins', async ({ relaunch }) => {
  const board = adeBoard((b) => {
    const task = b.tasks.find((x) => x.id === 'T_cart');
    if (task) task.sandbox = { access: 'write', harden: false, network: 'on', hosts: [] };
  });
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: board },
  ]);
  await openMenu(page, 'T_cart');
  await pickSandbox(page, 'sandbox-harden');
  await expect.poll(() => calls(control, IPC.adeTaskUpdateTask)).toHaveLength(1);
  const pinned = contract<{ patch: unknown }>('ade-task-sandbox', 'args:AdeTaskService.UpdateTask');
  expect(calls(control, IPC.adeTaskUpdateTask)[0]?.args).toEqual({
    taskId: 'T_cart',
    patch: pinned.patch,
  });
});

test('the network choice is disabled until the sandbox has access', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await openMenu(page, 'T_cart');
  await page.locator(item('sandbox')).click();
  for (const id of ['sandbox-network-on', 'sandbox-network-off', 'sandbox-network-allowlist']) {
    await expect(page.locator(item(id))).toHaveAttribute('data-disabled', '');
  }
  await expect(page.locator(item('sandbox-hosts'))).toHaveAttribute('data-disabled', '');
});

test('Model API only saves the network off', async ({ relaunch }) => {
  const board = adeBoard((b) => {
    const task = b.tasks.find((x) => x.id === 'T_cart');
    if (task) task.sandbox = { access: 'write', harden: false, network: 'on', hosts: [] };
  });
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: board },
  ]);
  await openMenu(page, 'T_cart');
  await pickSandbox(page, 'sandbox-network-off');
  await expect.poll(() => calls(control, IPC.adeTaskUpdateTask)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskUpdateTask)[0]?.args).toMatchObject({
    taskId: 'T_cart',
    patch: { sandbox: { access: 'write', harden: false, network: 'off', hosts: [] } },
  });
});

test('contract: Allowlist with no hosts opens the editor and saves the flow test patch', async ({
  relaunch,
}) => {
  const board = adeBoard((b) => {
    const task = b.tasks.find((x) => x.id === 'T_cart');
    if (task) task.sandbox = { access: 'write', harden: false, network: 'on', hosts: [] };
  });
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: board },
  ]);
  await openMenu(page, 'T_cart');
  await pickSandbox(page, 'sandbox-network-allowlist');
  const dialog = page.locator(t('ade-sandbox-hosts-dialog'));
  await expect(dialog).toBeVisible();
  expect(calls(control, IPC.adeTaskUpdateTask)).toHaveLength(0);
  const hosts = contract<{ patch: { sandbox: { hosts: string[] } } }>(
    'ade-sandbox-network',
    'args:AdeTaskService.UpdateTask',
  ).patch.sandbox.hosts;
  const input = dialog.locator(`${t('ade-sandbox-hosts-input')} input`);
  for (const host of hosts) {
    await input.fill(host);
    await input.press('Enter');
  }
  await page.locator(t('ade-sandbox-hosts-save')).click();
  await expect.poll(() => calls(control, IPC.adeTaskUpdateTask)).toHaveLength(1);
  const pinned = contract<{ patch: unknown }>(
    'ade-sandbox-network',
    'args:AdeTaskService.UpdateTask',
  );
  expect(calls(control, IPC.adeTaskUpdateTask)[0]?.args).toEqual({
    taskId: 'T_cart',
    patch: pinned.patch,
  });
  await expect(dialog).toBeHidden();
});

test('Edit hosts reopens the editor with the saved hosts and shows the backend refusal', async ({
  relaunch,
}) => {
  const saved = contract<{ sandbox: unknown; sandboxDenial: unknown }>(
    'ade-sandbox-network',
    'Task#allowlist',
  ).sandbox as { hosts: string[] };
  const board = adeBoard((b) => {
    const task = b.tasks.find((x) => x.id === 'T_cart');
    if (task) task.sandbox = saved;
  });
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: board },
    {
      channel: IPC.adeTaskUpdateTask,
      error: { code: 'E_BAD_REQUEST', message: 'bad host: evil host' },
    },
  ]);
  await openMenu(page, 'T_cart');
  await pickSandbox(page, 'sandbox-hosts');
  const dialog = page.locator(t('ade-sandbox-hosts-dialog'));
  for (const host of saved.hosts) await expect(dialog).toContainText(host);
  await page.locator(t('ade-sandbox-hosts-save')).click();
  await expect(page.locator(t('ade-sandbox-hosts-error'))).toContainText('bad host');
  await expect(dialog).toBeVisible();
});
