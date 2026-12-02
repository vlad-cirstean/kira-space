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
  const field = (id: string) => page.locator(t(`exec-approval-field-${id}`));
  await expect(field('action')).toContainText('run');
  await expect(page.locator(t('exec-approval-headline'))).toContainText('alpine');
  await expect(field('image')).toContainText('alpine');
  // Mounts: source, an arrow, target and a mode badge (green ro, amber rw); only the rw mount carries a note.
  const mounts = field('mounts');
  await expect(mounts.locator('[data-shape="mount"]')).toHaveCount(2);
  await expect(mounts.locator('[data-shape="mount"]').first()).toContainText('./data');
  await expect(
    mounts.locator('[data-shape="mount"]').first().locator('.codicon-arrow-right'),
  ).toHaveCount(1);
  const modes = mounts.locator(t('exec-mount-mode'));
  await expect(modes).toHaveText(['ro', 'rw']);
  await expect(modes.first().locator('.codicon-lock')).toHaveCount(1);
  await expect(modes.nth(1).locator('.codicon-unlock')).toHaveCount(1);
  await expect(mounts.locator('[data-token="path"]').first()).toHaveClass(/text-syntax-function/);
  await expect(mounts.locator(t('exec-approval-field-note'))).toHaveText([
    'The container can change these host files.',
  ]);
  // Ports: host, an arrow, container; the environment as a KEY=VALUE pill.
  const ports = field('ports').locator('[data-shape="port"]');
  await expect(ports.locator('[data-token="number"]')).toHaveText(['8080', '80']);
  await expect(ports.locator('.codicon-arrow-right')).toHaveCount(1);
  await expect(field('env').locator('[data-shape="kv"]')).toContainText('LOG=debug');
  // --rm is an option pill in the caution tone; its hint shares the line and never repeats the label.
  const options = page.locator(t('exec-approval-options'));
  const rm = options.locator(t('exec-approval-field-autoRemove'));
  await expect(rm).toHaveAttribute('data-tone', 'warn');
  await expect(rm).toContainText('Remove on exit');
  const rmHint = options.locator(t('exec-approval-field-note'));
  await expect(rmHint).toHaveText('Its filesystem is lost when it stops.');
  await expect(rmHint).not.toContainText('Remove on exit');
  await expect(field('command')).toHaveText('ls /data');
  await expect(field('command').locator('[data-token="cmd"]')).toHaveCount(2);
  await expect(page.locator(t('exec-approval-fields'))).not.toContainText('--rm');
  await expect(page.locator(t('exec-approval-fields'))).not.toContainText('\\');
  const toggle = page.locator(t('exec-approval-raw-toggle'));
  await expect(toggle).toHaveAttribute('aria-expanded', 'false');
  await toggle.click();
  await expect(page.locator(t('exec-approval-raw-line'))).toHaveText([
    'docker --context colima run \\',
    '--rm \\',
    '-v ./data:/data:ro \\',
    '-v cache:/cache \\',
    '-p 8080:80 \\',
    '-e LOG=debug \\',
    'alpine ls /data',
  ]);
  await expect(part(page, 'server')).toContainText('unix:///tmp/colima.sock');
  await expect(page.locator(t('approval-target-name'))).toContainText('colima');
});

test('contract: a gh merge card is destructive and names the repository and host', async ({
  relaunch,
}) => {
  const it = item('ghMerge');
  const { window: page } = await relaunch({});
  await pushApprovals(page, [liveItem(it)]);
  await expect(page.locator(t('approval-operation'))).toContainText('Destructive');
  const headline = page.locator(t('exec-approval-headline'));
  await expect(headline).toContainText('pr merge');
  await expect(headline).toContainText('#12');
  await expect(page.locator(t('exec-approval-field-pullRequest'))).toContainText('#12');
  await expect(page.locator(t('exec-approval-field-mergeMethod'))).toContainText('squash');
  await expect(
    page.locator(t('exec-approval-field-mergeMethod')).locator(t('exec-approval-field-note')),
  ).toContainText('become one commit');
  // --delete-branch is an option pill in the caution tone.
  await expect(page.locator(t('exec-approval-field-deleteBranch'))).toHaveAttribute(
    'data-tone',
    'warn',
  );
  // The repository sits in the header, not a field.
  await expect(page.locator(t('exec-approval-field-repo'))).toHaveCount(0);
  await page.locator(t('exec-approval-raw-toggle')).click();
  await expect(page.locator(t('exec-approval-raw-line'))).toHaveText([
    'gh pr merge 12 \\',
    '--auto \\',
    '--delete-branch \\',
    '--squash \\',
    '-R acme/api',
  ]);
  await expect(page.locator(t('approval-target-name'))).toContainText('acme/api');
  await expect(part(page, 'server')).toContainText('github.com');
});

test('contract: a docker rm -f card shows force as an error pill', async ({ relaunch }) => {
  const it = item('dockerRmForce');
  const { window: page } = await relaunch({});
  await pushApprovals(page, [liveItem(it)]);
  await expect(page.locator(t('approval-operation'))).toContainText('Destructive');
  await expect(page.locator(t('exec-approval-headline'))).toContainText('rm');
  const force = page.locator(t('exec-approval-field-force'));
  await expect(force).toHaveAttribute('data-tone', 'error');
  await expect(page.locator(t('exec-approval-field-note'))).toHaveText(
    'Removes running containers without stopping them first.',
  );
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
