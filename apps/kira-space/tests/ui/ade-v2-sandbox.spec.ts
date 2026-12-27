import { expect, test } from './fixtures';
import { type AdeBoardFx, adeBoard, openPlan } from './support/adeV2';
import { t } from './support/capture';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';

// The task chip, the denial wait and Acknowledge. Frontend half of adeflow
// TestSandboxNetworkAllowlist (contract ade-sandbox-network); the phone half is
// tests/mobile/sandbox.spec.ts.

const SCENARIO = 'ade-sandbox-network';
const TASK = 'T_cart';
const card = `[data-testid="ade-card"][data-task-id="${TASK}"]`;
const chip = `${card} ${t('ade-sandbox-chip')}`;

type Coverage = Record<'access' | 'network' | 'harden', 'enforced' | 'advisory'>;
type PinnedTask = { sandbox: unknown; sandboxDenial: unknown };

/** The board with the flow test's sandbox and denial (or none) on the task. */
function boardOf(which: 'Task#denied' | 'Task#acked', coverage?: Coverage): AdeBoardFx {
  const pinned = contract<PinnedTask>(SCENARIO, which);
  return adeBoard((b) => {
    const task = b.tasks.find((x) => x.id === TASK);
    if (!task) throw new Error(`${TASK} missing`);
    task.sandbox = pinned.sandbox;
    task.sandboxDenial = pinned.sandboxDenial
      ? { ...(pinned.sandboxDenial as object), at: Date.now() - 60_000 }
      : null;
    b.sandboxCoverage = coverage ?? contract<Coverage>(SCENARIO, 'Board#coverage');
  });
}

test('contract: the chip shows the sandbox, its coverage and the denial wait', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: boardOf('Task#denied') },
  ]);
  const el = page.locator(chip);
  await expect(el).toHaveAttribute('data-access', 'write');
  await expect(el).toHaveAttribute('data-network', 'allowlist');
  await expect(el).toHaveAttribute('data-coverage', 'enforced');
  await expect(el).toHaveAttribute('data-denied', 'true');
  await expect(page.locator(`${card} ${t('ade-task-status')}`)).toHaveAttribute(
    'data-kind',
    'sandbox blocked',
  );
  await el.click();
  const pop = page.locator(t('ade-sandbox-popover'));
  await expect(pop).toContainText('example.com');
  await expect(pop).toContainText('Enforced');
  await expect(pop.locator(t('ade-sandbox-exec-note'))).toContainText('outside the sandbox');
  await expect(pop.locator(t('ade-sandbox-denial'))).toContainText('evil.test:443');
});

test('contract: Acknowledge posts the flow test args once and clears the wait', async ({
  relaunch,
}) => {
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: boardOf('Task#denied') },
    { channel: IPC.adeTaskAckSandboxDenial, response: null },
  ]);
  await page.locator(chip).click();
  control.respond(IPC.adeTaskBoard, boardOf('Task#acked'));
  await page.locator(t('ade-sandbox-ack')).click();
  await expect.poll(() => calls(control, IPC.adeTaskAckSandboxDenial)).toHaveLength(1);
  const pinned = contract<{ taskId: string }>(SCENARIO, 'args:AdeTaskService.AckSandboxDenial');
  expect(calls(control, IPC.adeTaskAckSandboxDenial)[0]?.args).toEqual({
    ...pinned,
    taskId: TASK,
  });
  await expect(page.locator(chip)).not.toHaveAttribute('data-denied');
  await expect(page.locator(`${card} ${t('ade-task-status')}`)).toHaveCount(0);
  await expect(page.locator(t('ade-sandbox-popover'))).toHaveCount(0);
});

test('a refused Acknowledge keeps the popover and says why', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: boardOf('Task#denied') },
    {
      channel: IPC.adeTaskAckSandboxDenial,
      error: { code: 'invalid', message: 'The denial is gone.' },
    },
  ]);
  await page.locator(chip).click();
  await page.locator(t('ade-sandbox-ack')).click();
  await expect.poll(() => calls(control, IPC.adeTaskAckSandboxDenial)).toHaveLength(1);
  await expect(page.locator(t('ade-sandbox-ack-error'))).toBeVisible();
  await expect(page.locator(t('ade-sandbox-popover'))).toBeVisible();
});

test('a machine that cannot enforce a setting shows the chip as advisory', async ({ relaunch }) => {
  const advisory: Coverage = { access: 'advisory', network: 'advisory', harden: 'advisory' };
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: boardOf('Task#acked', advisory) },
  ]);
  const el = page.locator(chip);
  await expect(el).toHaveAttribute('data-coverage', 'advisory');
  await expect(el).toContainText('Advisory');
  await expect(el).not.toHaveAttribute('data-denied');
});

test('a task with the sandbox off and no denial has no chip', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await expect(page.locator(card)).toBeVisible();
  await expect(page.locator(t('ade-sandbox-chip'))).toHaveCount(0);
});
