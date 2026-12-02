import type { Page } from '@playwright/test';
import type { ApprovalItem } from '@shared/domain/approvals';
import { liveItem, pushApprovals } from '@workbench/testing/ui/approvals';
import { defaultSettings } from '../../../frontend/src/state/settingsDomain';
import { expect, studioTest as test } from '../fixtures';
import { contract } from '../support/contract';
import { IPC } from '../support/ipcChannels';
import { execBase, openExecPane, settingsWith } from './support/execPane';

// Contract dbmcp-exec-cli. Backend half: dbmcpflow TestExecCLI. docker and gh commands that need the owner park as
// exec.run items with their rendered facts; the Exec pane lists both CLIs and takes rules on their own targets.

const item = (key: string) => contract<ApprovalItem>('dbmcp-exec-cli', key);
const t = (id: string) => `[data-testid="${id}"]`;
const part = (page: Page, label: string) =>
  page.locator(`[data-testid="approval-target-part"][data-part="${label}"]`);

test('contract: a docker run card shows the image, command, mounts, endpoint and context', async ({
  relaunch,
}) => {
  const it = item('dockerRunMount');
  const { window: page } = await relaunch({});
  await pushApprovals(page, [liveItem(it)]);
  await expect(page.locator(t('approval-operation'))).toContainText('Write');
  await expect(page.locator(t('exec-approval-summary'))).toContainText('Run alpine ls /data');
  const details = page.locator(t('exec-approval-detail'));
  await expect(details.filter({ hasText: /^alpine$/ })).toHaveCount(1);
  await expect(details.filter({ hasText: './data -> /data (ro)' })).toHaveCount(1);
  // The mount splits into path, separator, path, separator, mode; --rm and -v each carry a note.
  const mount = page.locator(`${t('exec-approval-command-flag')}[data-flag="volume"]`);
  await expect(mount).toContainText('-v ./data:/data:ro');
  await expect(mount.locator('[data-token="path"]')).toHaveCount(2);
  await expect(mount.locator('[data-token="path"]').first()).toHaveClass(/text-syntax-function/);
  await expect(mount.locator(t('exec-approval-command-note'))).toContainText('read-only');
  await expect(
    page
      .locator(`${t('exec-approval-command-flag')}[data-flag="rm"]`)
      .locator(t('exec-approval-command-note')),
  ).toContainText('deleted on exit');
  // The image and the inner command close the command.
  await expect(page.locator(t('exec-approval-command-tail'))).toHaveText('alpine ls /data');
  await expect(
    page.locator(t('exec-approval-command-tail')).locator('[data-token="cmd"]'),
  ).toHaveCount(2);
  const toggle = page.locator(t('exec-approval-raw-toggle'));
  await expect(toggle).toHaveAttribute('aria-expanded', 'false');
  await toggle.click();
  await expect(page.locator(t('exec-approval-raw'))).toContainText(
    'docker --context colima run --rm -v ./data:/data:ro alpine ls /data',
  );
  await expect(part(page, 'server')).toContainText('unix:///tmp/colima.sock');
  await expect(part(page, 'context')).toContainText('colima');
});

test('contract: a gh merge card is destructive and names the repository and host', async ({
  relaunch,
}) => {
  const it = item('ghMerge');
  const { window: page } = await relaunch({});
  await pushApprovals(page, [liveItem(it)]);
  await expect(page.locator(t('approval-operation'))).toContainText('Destructive');
  await expect(page.locator(t('exec-approval-summary'))).toContainText(
    'Merge pull request 12 (squash)',
  );
  await expect(page.locator(t('exec-approval-command-head'))).toHaveText(/^gh pr merge 12 \\$/);
  await expect(
    page.locator(`${t('exec-approval-command-flag')}[data-flag="repo"]`),
  ).toHaveAttribute('data-role', 'target');
  await expect(
    page
      .locator(`${t('exec-approval-command-flag')}[data-flag="squash"]`)
      .locator(t('exec-approval-command-note')),
  ).toContainText('one commit');
  await page.locator(t('exec-approval-raw-toggle')).click();
  await expect(page.locator(t('exec-approval-raw'))).toContainText(
    'gh pr merge 12 --squash -R acme/api',
  );
  await expect(page.locator(t('approval-target-name'))).toContainText('acme/api');
  await expect(part(page, 'server')).toContainText('github.com');
  await expect(part(page, 'repo')).toContainText('acme/api');
});

type Rule = {
  action: 'allow' | 'ask' | 'deny';
  tool: string;
  verbs: string[];
  targets: string[];
  effects: string[];
};
type RulesPatch = { patch: { dbMcp: { execRules: Rule[] } } };
type Tools = { tools: { binary: string }[] };

const base = execBase;

// Backend half: dbmcpflow TestExecCLI/cliList, the same listing.
test('contract: the exec pane lists docker and gh next to curl and kubectl', async ({
  relaunch,
}) => {
  const list = contract<Tools>('dbmcp-exec-cli', 'cliList');
  const { window: page } = await relaunch({
    control: [settingsWith({}), { channel: IPC.dbMcpExecTools, response: list }],
  });
  await openExecPane(page);
  await expect(page.locator(t('settings-exec-tool-status-docker'))).toContainText('Installed');
  await expect(page.locator(t('settings-exec-tool-status-gh'))).toContainText('Installed');
  await expect(page.locator(t('settings-exec-tool-status-curl'))).toContainText('Built in');
  await expect(page.locator(t('settings-exec-tool-status-kubectl'))).toBeVisible();
});

// Backend half: dbmcpflow TestExecCLI/ghAllowRule, which applies the same list and runs the command unasked.
test('contract: a gh rule takes repository targets and sends the list the backend enforces', async ({
  relaunch,
}) => {
  const list = contract<Tools>('dbmcp-exec-cli', 'cliList');
  const allow = contract<RulesPatch>('dbmcp-exec-cli', 'args:SettingsService.Set#ghAllowRule');
  const { window: page, control } = await relaunch({
    control: [
      settingsWith({}),
      { channel: IPC.dbMcpExecTools, response: list },
      {
        channel: IPC.settingsSet,
        args: allow,
        response: {
          ...defaultSettings,
          dbMcp: { ...base, execRules: allow.patch.dbMcp.execRules },
        },
      },
    ],
  });
  await openExecPane(page);
  await page.click(t('settings-exec-rules-add-gh'));
  await expect(page.locator(t('exec-rule-dialog'))).toContainText('Repositories');
  const input = page.locator('[data-testid="exec-rule-targets"] input');
  await expect(input).toHaveAttribute('placeholder', 'github.com/acme/*');
  await page.click(t('exec-rule-action-allow'));
  await input.fill('github.com/acme/*');
  await input.press('Enter');
  await page.click(t('exec-rule-verb-pr'));
  await page.click(t('exec-rule-effect-write'));
  await page.click(t('exec-rule-save'));
  await expect
    .poll(() => control.log().find((e) => e.channel === IPC.settingsSet)?.args)
    .toEqual(allow);
  await expect(page.locator(t('settings-exec-rule-gh'))).toContainText('github.com/acme/*');
});

test('a docker rule asks for Docker contexts', async ({ relaunch }) => {
  const list = contract<Tools>('dbmcp-exec-cli', 'cliList');
  const { window: page } = await relaunch({
    control: [settingsWith({}), { channel: IPC.dbMcpExecTools, response: list }],
  });
  await openExecPane(page);
  await page.click(t('settings-exec-rules-add-docker'));
  await expect(page.locator(t('exec-rule-dialog'))).toContainText('Docker contexts');
  await expect(page.locator(t('exec-rule-target-forms'))).toContainText('docker context ls');
});
