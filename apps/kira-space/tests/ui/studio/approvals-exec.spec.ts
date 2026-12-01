import type { ApprovalItem } from '@shared/domain/approvals';
import { answeredOk, liveItem, pushApprovals } from '@workbench/testing/ui/approvals';
import { defaultSettings } from '../../../frontend/src/state/settingsDomain';
import { expect, studioTest as test } from '../fixtures';
import { contract } from '../support/contract';
import { IPC } from '../support/ipcChannels';
import { openSettings } from './support/settings';

// Contract dbmcp-exec. Backend half: dbmcpflow TestExecTool. An exec call that needs the owner parks as an
// exec.run item: kubectl with its rendered facts, curl with the masked request, an unsupported command as raw text.

const item = (key: string) => contract<ApprovalItem>('dbmcp-exec', key);
const t = (id: string) => `[data-testid="${id}"]`;

test('contract: a destructive kubectl command shows its facts and Run answers by id', async ({
  relaunch,
}) => {
  const it = item('destructive');
  const { window: page, control } = await relaunch({
    control: [{ channel: IPC.approvalsAnswer, response: answeredOk([it.id]) }],
  });
  await pushApprovals(page, [liveItem(it)]);
  await expect(page.locator(t('approval-operation'))).toContainText('Destructive');
  await expect(page.locator(t('exec-approval-summary'))).toContainText('Delete pod web-1');
  await expect(page.locator(t('exec-approval-argv'))).toContainText('kubectl delete pod web-1');
  await expect(page.locator(t('exec-approval-outside'))).toHaveCount(0);
  await page.click(`[data-testid="approval-approve-${it.id}"]`);
  await expect
    .poll(() => control.log().find((e) => e.channel === IPC.approvalsAnswer)?.args)
    .toEqual({ ids: [it.id], approve: true, options: null });
});

test('contract: a curl write shows the masked request and no token', async ({ relaunch }) => {
  const it = item('curlWrite');
  const { window: page } = await relaunch({});
  await pushApprovals(page, [liveItem(it)]);
  await expect(page.locator(t('exec-approval-box-request'))).toContainText('POST');
  await expect(page.locator(t('exec-approval-box-request'))).toContainText('{{secret.tok}}');
  await expect(page.locator(t('exec-approval-argv'))).toHaveCount(0);
  await expect(page.locator(t('approval-body'))).not.toContainText('tok-exec-secret');
});

test('contract: an unsupported command shows its raw text and says Kira cannot classify it', async ({
  relaunch,
}) => {
  const it = item('outside');
  const { window: page } = await relaunch({});
  await pushApprovals(page, [liveItem(it)]);
  await expect(page.locator(t('exec-approval-raw'))).toContainText('kubectl get pods --bogus');
  await expect(page.locator(t('exec-approval-outside'))).toBeVisible();
  await expect(page.locator(t('exec-approval-declared'))).toContainText('read');
});

test('contract: a curl with a response filter shows the Return line', async ({ relaunch }) => {
  const it = item('selectText');
  const { window: page } = await relaunch({});
  await pushApprovals(page, [liveItem(it)]);
  await expect(page.locator(t('exec-approval-select'))).toContainText('split("\\n")');
  await expect(page.locator(t('exec-approval-box-select'))).toContainText('Return');
});

test('contract: a curl login shows the names it keeps', async ({ relaunch }) => {
  const it = item('keepLogin');
  const { window: page } = await relaunch({});
  await pushApprovals(page, [liveItem(it)]);
  await expect(page.locator(t('exec-approval-keeps'))).toContainText('login');
  await expect(page.locator(t('approval-body'))).not.toContainText('t-123');
});

test('contract: a curl with an environment shows the placeholder, never its value', async ({
  relaunch,
}) => {
  const it = item('curlEnv');
  const { window: page } = await relaunch({});
  await pushApprovals(page, [liveItem(it)]);
  await expect(page.locator(t('exec-approval-box-request'))).toContainText('{{token}}');
  await expect(page.locator(t('exec-approval-select'))).toHaveCount(0);
  await expect(page.locator(t('approval-body'))).not.toContainText('tok-9f2c1d7a-plain');
});

// Backend half: dbmcpflow TestExecTool/unknownDeny, the same patch.
test('contract: the unknown-command control sends execUnknown deny', async ({ relaunch }) => {
  const deny = contract<unknown>('dbmcp-exec', 'args:SettingsService.Set#execUnknown');
  const enabled = { ...defaultSettings.dbMcp, execTool: true };
  const { window: page, control } = await relaunch({
    control: [
      { channel: IPC.settingsGetAll, response: { ...defaultSettings, dbMcp: enabled } },
      {
        channel: IPC.settingsSet,
        response: { ...defaultSettings, dbMcp: { ...enabled, execUnknown: 'deny' } },
      },
    ],
  });
  await openSettings(page);
  await page.click('[data-testid="settings-section-Studio MCP"]');
  await expect(page.locator(t('settings-db-mcp-exec-unknown-ask'))).toHaveAttribute(
    'data-state',
    'on',
  );
  await page.click(t('settings-db-mcp-exec-unknown-deny'));
  await expect
    .poll(() => control.log().find((e) => e.channel === IPC.settingsSet)?.args)
    .toEqual(deny);
  await expect(page.locator(t('settings-db-mcp-exec-unknown-deny'))).toHaveAttribute(
    'data-state',
    'on',
  );
});
