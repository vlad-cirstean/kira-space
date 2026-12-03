import type { Page } from '@playwright/test';
import type { ApprovalItem } from '@shared/domain/approvals';
import { answeredOk, liveItem, pushApprovals } from '@workbench/testing/ui/approvals';
import { defaultSettings } from '../../../frontend/src/state/settingsDomain';
import { expect, studioTest as test } from '../fixtures';
import { contract } from '../support/contract';
import { IPC } from '../support/ipcChannels';
import { expectOn } from '../support/toggleGroup';
import { installClipboardSpy, lastClipboardWrite } from './support/clipboard';
import { execBase, openExecPane, settingsWith } from './support/execPane';

// Contract dbmcp-exec. Backend half: dbmcpflow TestExecTool. An exec call that needs the owner parks as an
// exec.run item: kubectl with its rendered facts, curl with the masked request, an unsupported command as raw text.

const item = (key: string) => contract<ApprovalItem>('dbmcp-exec', key);
const t = (id: string) => `[data-testid="${id}"]`;
const field = (page: Page, id: string) => page.locator(t(`exec-approval-field-${id}`));

// The raw command sits behind a closed disclosure: absent until opened.
async function openRaw(page: Page) {
  const toggle = page.locator(t('exec-approval-raw-toggle'));
  await expect(toggle).toHaveAttribute('aria-expanded', 'false');
  await expect(page.locator(t('exec-approval-raw'))).toHaveCount(0);
  await toggle.click();
  await expect(toggle).toHaveAttribute('aria-expanded', 'true');
  return page.locator(t('exec-approval-raw'));
}

test('contract: a destructive kubectl command shows its facts and Run answers by id', async ({
  relaunch,
}) => {
  const it = item('destructive');
  const { window: page, control } = await relaunch({
    control: [{ channel: IPC.approvalsAnswer, response: answeredOk([it.id]) }],
  });
  await pushApprovals(page, [liveItem(it)]);
  await expect(page.locator(t('approval-operation'))).toContainText('Destructive');
  await expect(page.locator(t('exec-approval-box-command'))).toBeVisible();
  // One labelled field per concern, action first; the context is in the header, not a field.
  // The action and what it acts on are the headline; the other concerns are labelled rows.
  const headline = page.locator(t('exec-approval-headline'));
  await expect(page.locator(`${t('exec-approval-fields')} dt`)).toHaveText(['Namespace']);
  await expect(field(page, 'action')).toContainText('delete');
  // A destructive verb: the trash glyph in the error tone.
  await expect(field(page, 'action').locator('.codicon-trash')).toHaveClass(/text-error/);
  await expect(field(page, 'action').locator('[data-token="verb"]')).toHaveCount(0);
  await expect(headline).toContainText('pod');
  await expect(headline).toContainText('web-1');
  await expect(field(page, 'kind').locator('.codicon-vm')).toHaveCount(1);
  await expect(field(page, 'name')).toContainText('web-1');
  await expect(field(page, 'namespace')).toHaveText('default');
  await expect(page.locator(t('exec-approval-field-context'))).toHaveCount(0);
  await expect(page.locator(t('exec-approval-fields'))).not.toContainText('--context');
  const raw = await openRaw(page);
  await expect(raw.locator(t('exec-approval-raw-line'))).toHaveText([
    'kubectl delete pod web-1 \\',
    '-n default \\',
    '--context kind-dev',
  ]);
  await expect(page.locator(t('exec-approval-outside'))).toHaveCount(0);
  await page.click(`[data-testid="approval-approve-${it.id}"]`);
  await expect
    .poll(() => control.log().find((e) => e.channel === IPC.approvalsAnswer)?.args)
    .toEqual({ ids: [it.id], approve: true, options: null });
});

// Backend half: dbmcpflow TestExecKube/oneView, the same command.
test('contract: an apply with a redirect is one typed view: command, out line and derived facts', async ({
  relaunch,
}) => {
  const it = item('oneView');
  const { window: page } = await relaunch({});
  await pushApprovals(page, [liveItem(it)]);
  await expect(page.locator(t('exec-approval-box-command'))).toHaveCount(1);
  await expect(field(page, 'action')).toContainText('apply');
  await expect(field(page, 'file')).toHaveText('k.yaml');
  await expect(field(page, 'writesTo')).toContainText('out.txt');
  await expect(page.locator(t('exec-approval-fact'))).toContainText(
    'Creates or updates: Deployment, Service.',
  );
  // Nothing twice: no headline, detail rows or command label.
  await expect(page.locator(t('exec-approval-summary'))).toHaveCount(0);
  await expect(page.locator(t('exec-approval-detail'))).toHaveCount(0);
  await expect(page.locator(t('exec-approval-command-row'))).toHaveCount(0);
});

test('contract: a kubectl scale shows its replicas as a field and no note on a plain count', async ({
  relaunch,
}) => {
  const it = item('scale');
  const { window: page } = await relaunch({});
  await pushApprovals(page, [liveItem(it)]);
  await installClipboardSpy(page);
  await expect(page.locator(t('exec-approval-headline'))).toContainText('scale');
  // The resource is a kube kind badge with its glyph, then the name.
  await expect(field(page, 'resource')).toContainText('deployment');
  await expect(field(page, 'resource').locator('.codicon-layers')).toHaveCount(1);
  await expect(field(page, 'resource')).toContainText('orders-api');
  await expect(page.locator(`${t('exec-approval-fields')} dt`)).toHaveText([
    'Namespace',
    'Replicas',
  ]);
  await expect(field(page, 'namespace')).toHaveText('default');
  await expect(field(page, 'replicas')).toHaveText('3');
  await expect(field(page, 'replicas').locator('[data-token="number"]')).toHaveCount(1);
  // Each row leads with exactly one icon, in its key cell; no flag or line continuation shows outside the raw view.
  await expect(page.locator(`${t('exec-approval-fields')} dt .codicon`)).toHaveCount(2);
  await expect(page.locator(t('exec-approval-fields'))).not.toContainText('\\');
  await expect(page.locator(t('exec-approval-fields'))).not.toContainText('--');
  await expect(page.locator(t('exec-approval-field-note'))).toHaveCount(0);
  const raw = await openRaw(page);
  const lines = raw.locator(t('exec-approval-raw-line'));
  await expect(lines).toHaveText([
    'kubectl scale deployment/orders-api \\',
    '--replicas 3 \\',
    '-n default \\',
    '--context kind-dev',
  ]);
  await page.locator(t('exec-approval-raw-copy')).click();
  await expect
    .poll(() => lastClipboardWrite(page))
    .toBe('kubectl scale deployment/orders-api --replicas 3 -n default --context kind-dev');
});

test('contract: a curl write shows the masked request and no token', async ({ relaunch }) => {
  const it = item('curlWrite');
  const { window: page } = await relaunch({});
  await pushApprovals(page, [liveItem(it)]);
  await expect(page.locator(t('exec-approval-box-request'))).toContainText('POST');
  await expect(page.locator(t('exec-approval-box-request'))).toContainText('{{secret.tok}}');
  // curl keeps its request box; the raw command sits behind the disclosure, the secret as a name.
  await expect(page.locator(t('exec-approval-box-command'))).toHaveCount(0);
  const raw = await openRaw(page);
  await expect(raw).toContainText('{{secret.tok}}');
  await expect(raw.locator('[data-token="var"]')).toHaveText('{{secret.tok}}');
  await expect(page.locator(t('approval-body'))).not.toContainText('tok-exec-secret');
});

test('contract: a curl header with a literal key shows it masked in the raw command', async ({
  relaunch,
}) => {
  const it = item('curlLiteralKey');
  const { window: page } = await relaunch({});
  await pushApprovals(page, [liveItem(it)]);
  const raw = await openRaw(page);
  await expect(raw).toContainText('X-Api-Key: ••••');
  await expect(raw).not.toContainText('sk-live123456');
  await expect(raw.locator('[data-token="masked"]')).toHaveCount(1);
});

test('contract: an unsupported command shows its raw text and says Kira cannot classify it', async ({
  relaunch,
}) => {
  const it = item('outside');
  const { window: page } = await relaunch({});
  await pushApprovals(page, [liveItem(it)]);
  // An unclassified command is open, no disclosure, formatted and highlighted like the others.
  await expect(page.locator(t('exec-approval-raw-line'))).toHaveText([
    'kubectl get pods \\',
    '--bogus \\',
    '--context kind-dev',
  ]);
  await expect(page.locator(t('exec-approval-raw-line')).first()).toContainText('kubectl get pods');
  await expect(
    page.locator(`${t('exec-approval-raw-line')} [data-token="flag"]`).first(),
  ).toBeVisible();
  await expect(page.locator(t('exec-approval-raw-toggle'))).toHaveCount(0);
  await expect(page.locator(t('exec-approval-notes'))).toHaveCount(0);
  await expect(page.locator(t('exec-approval-outside'))).toBeVisible();
  await expect(page.locator(t('exec-approval-declared'))).toContainText('read');
});

test('contract: an unsupported command shows each note on the line of its flag', async ({
  relaunch,
}) => {
  const it = item('outsideNotes');
  const { window: page } = await relaunch({});
  await pushApprovals(page, [liveItem(it)]);
  await installClipboardSpy(page);
  await expect(page.locator(t('exec-approval-raw-toggle'))).toHaveCount(0);
  await expect(page.locator(t('exec-approval-raw-line'))).toHaveText([
    'kubectl delete pod web-1 \\',
    '--grace-period=0 \\',
    '--force \\',
    '--context kind-dev',
  ]);
  // Copy writes the agent's verbatim text, not the formatted lines.
  await page.locator(t('exec-approval-raw-copy')).click();
  await expect
    .poll(() => lastClipboardWrite(page))
    .toBe('kubectl delete pod web-1 --grace-period=0 --force --context kind-dev');
  // Both notes attach to their raw lines (the payload names each flag as written), so no fallback row.
  await expect(page.locator(t('exec-approval-notes'))).toHaveCount(0);
  const line = (text: string) =>
    page.locator(
      `${t('exec-approval-raw-line')}:has-text("${text}") + ${t('exec-approval-field-note')}`,
    );
  for (const flag of ['--grace-period=0', '--force']) {
    // Each note leads with a glyph in its tone: both are errors.
    await expect(line(flag)).toHaveAttribute('data-tone', 'error');
    await expect(line(flag).locator('.codicon-error')).toHaveCount(1);
  }
  await expect(page.locator(t('exec-approval-field-note'))).toHaveCount(2);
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

const curlItem = (key: string) => contract<ApprovalItem>('dbmcp-exec-curl', `item#${key}`);

test('contract: curl bodies and methods show as the masked request', async ({ relaunch }) => {
  const { window: page } = await relaunch({});
  await pushApprovals(page, [liveItem(curlItem('json'))]);
  const box = page.locator(t('exec-approval-box-request'));
  await expect(box).toContainText('POST');
  await expect(box).toContainText('"tags"');
  await expect(box).toContainText('{{token}}');
  await expect(page.locator(t('exec-approval-box-command'))).toHaveCount(0);
  await expect(page.locator(t('exec-approval-raw-toggle'))).toBeVisible();
});

test('contract: curl form fields show as pairs', async ({ relaunch }) => {
  const { window: page } = await relaunch({});
  await pushApprovals(page, [liveItem(curlItem('form'))]);
  await expect(page.locator(t('exec-approval-box-request'))).toContainText('grant_type');
});

test('contract: a curl DELETE shows its method', async ({ relaunch }) => {
  const { window: page } = await relaunch({});
  await pushApprovals(page, [liveItem(curlItem('delete'))]);
  await expect(page.locator(t('exec-approval-box-request'))).toContainText('DELETE');
});

type Rule = {
  action: 'allow' | 'ask' | 'deny';
  tool: string;
  verbs: string[];
  targets: string[];
  effects: string[];
};
type RulesPatch = { patch: { dbMcp: { execRules: Rule[] } } };
type DefaultsPatch = { patch: { dbMcp: { execDefaults: Record<string, unknown> } } };
type Tools = { tools: { binary: string }[] };

const base = execBase;
const setRules = (patch: RulesPatch, execRules: Rule[]) => ({
  channel: IPC.settingsSet,
  args: patch,
  response: { ...defaultSettings, dbMcp: { ...base, execRules } },
});
const rulesOf = (key: string) =>
  contract<RulesPatch>('dbmcp-exec', `args:SettingsService.Set#${key}`);

async function addRule(
  page: Page,
  tool: string,
  rule: { action: Rule['action']; target: string; verbs: string[]; effects: string[] },
) {
  await page.click(t(`settings-exec-rules-add-${tool}`));
  await page.click(t(`exec-rule-action-${rule.action}`));
  const input = page.locator('[data-testid="exec-rule-targets"] input');
  await input.fill(rule.target);
  await input.press('Enter');
  if (rule.verbs.includes('*')) await page.click(t('exec-rule-any-verb'));
  else for (const v of rule.verbs) await page.click(t(`exec-rule-verb-${v}`));
  if (rule.effects.includes('*')) await page.click(t('exec-rule-any-effect'));
  else for (const e of rule.effects) await page.click(t(`exec-rule-effect-${e}`));
  await page.click(t('exec-rule-save'));
  await expect(page.locator(t('exec-rule-dialog'))).toHaveCount(0);
}

// Backend half: dbmcpflow TestExecTool/cliList and cliMissing, the same listing.
test('contract: the exec pane lists each CLI with its status and no steps when installed', async ({
  relaunch,
}) => {
  const list = contract<Tools>('dbmcp-exec', 'cliList');
  const { window: page } = await relaunch({
    control: [settingsWith({}), { channel: IPC.dbMcpExecTools, response: list }],
  });
  await openExecPane(page);
  await expect(page.locator(t('settings-exec-tool-status-curl'))).toContainText('Built in');
  await expect(page.locator(t('settings-exec-tool-status-kubectl'))).toContainText('Installed');
  await expect(page.locator(t('settings-exec-tool-steps-kubectl'))).toHaveCount(0);
  await expectOn(page.locator(t('settings-exec-default-kubectl-read-ask')));
  await expectOn(page.locator(t('settings-exec-default-kubectl-write-ask')));
  await expectOn(page.locator(t('settings-exec-default-curl-read-ask')));
});

test('contract: a missing CLI shows install steps for this OS and its docs link', async ({
  relaunch,
}) => {
  const list = contract<Tools>('dbmcp-exec', 'cliMissing');
  const { window: page } = await relaunch({
    control: [settingsWith({}), { channel: IPC.dbMcpExecTools, response: list }],
  });
  await openExecPane(page);
  await expect(page.locator(t('settings-exec-tool-status-kubectl'))).toContainText('Not installed');
  // The install step of the running OS plus the OS-less check step.
  await expect(page.locator(`${t('settings-exec-tool-steps-kubectl')} li`)).toHaveCount(2);
  await expect(page.locator(t('settings-exec-tool-docs-kubectl'))).toBeVisible();
  await expect(page.locator(t('settings-exec-tool-copy-kubectl-check'))).toBeVisible();
});

// Backend half: dbmcpflow TestExecTool/ruleDenyKube, ruleAllowKubeWrite, ruleAskBeatsDefault and
// ruleDenyBeatsAllow, which apply the same lists and assert what each command does.
test('contract: kubectl rules add, edit and remove send the lists the backend enforces', async ({
  relaunch,
}) => {
  const list = contract<Tools>('dbmcp-exec', 'cliList');
  const deny = rulesOf('ruleDenyKube');
  const allowWrite = rulesOf('ruleAllowKubeWrite');
  const ask = rulesOf('ruleAskBeatsDefault');
  const both = rulesOf('ruleDenyBeatsAllow');
  const first = both.patch.dbMcp.execRules[0];
  const { window: page, control } = await relaunch({
    control: [
      settingsWith({}),
      { channel: IPC.dbMcpExecTools, response: list },
      setRules(deny, deny.patch.dbMcp.execRules),
      setRules({ patch: { dbMcp: { execRules: [] } } }, []),
      setRules(allowWrite, allowWrite.patch.dbMcp.execRules),
      setRules(ask, ask.patch.dbMcp.execRules),
      setRules({ patch: { dbMcp: { execRules: [first] } } }, [first]),
      setRules(both, both.patch.dbMcp.execRules),
    ],
  });
  const lastSet = () =>
    control
      .log()
      .filter((e) => e.channel === IPC.settingsSet)
      .at(-1)?.args;
  const rows = page.locator(t('settings-exec-rule-kubectl'));

  await openExecPane(page);
  await expect(page.locator(t('settings-exec-rules-empty-kubectl'))).toBeVisible();

  await addRule(page, 'kubectl', {
    action: 'deny',
    target: 'kind-dev',
    verbs: ['delete'],
    effects: ['*'],
  });
  await expect.poll(lastSet).toEqual(deny);
  await expect(rows).toHaveCount(1);
  await expect(rows.first()).toContainText('Deny');
  await expect(rows.first()).toContainText('kind-dev');
  await expect(rows.first()).toContainText('delete');

  await rows.first().locator(t('exec-rule-remove')).click();
  await expect.poll(lastSet).toEqual({ patch: { dbMcp: { execRules: [] } } });
  await expect(page.locator(t('settings-exec-rules-empty-kubectl'))).toBeVisible();

  await addRule(page, 'kubectl', {
    action: 'allow',
    target: 'kind-*',
    verbs: ['scale'],
    effects: ['write'],
  });
  await expect.poll(lastSet).toEqual(allowWrite);

  // Edit the saved rule into the ask rule: the dialog starts from its values.
  await rows.first().locator(t('exec-rule-edit')).click();
  await expect(page.locator(t('exec-rule-verb-scale'))).toBeChecked();
  await page.click(t('exec-rule-action-ask'));
  await page.click(t('exec-rule-verb-scale'));
  await page.click(t('exec-rule-verb-get'));
  await page.click(t('exec-rule-effect-write'));
  await page.click(t('exec-rule-any-effect'));
  const input = page.locator('[data-testid="exec-rule-targets"] input');
  await page.locator('[data-testid="exec-rule-targets"] button').first().click();
  await input.fill('kind-dev');
  await input.press('Enter');
  await page.click(t('exec-rule-save'));
  await expect.poll(lastSet).toEqual(ask);
  await expect(rows).toHaveCount(1);

  await rows.first().locator(t('exec-rule-remove')).click();
  await addRule(page, 'kubectl', {
    action: 'allow',
    target: '*',
    verbs: ['*'],
    effects: ['*'],
  });
  await expect(page.locator(t('settings-exec-allow-any-kubectl'))).toBeVisible();
  await addRule(page, 'kubectl', {
    action: 'deny',
    target: '*',
    verbs: ['delete'],
    effects: ['*'],
  });
  await expect.poll(lastSet).toEqual(both);
  await expect(rows).toHaveCount(2);
});

// Backend half: dbmcpflow TestExecTool/curlAskRule, curlDenyRule and the curl allow case.
test('contract: curl rules use host targets and send the lists the backend enforces', async ({
  relaunch,
}) => {
  const list = contract<Tools>('dbmcp-exec', 'cliList');
  const allow = rulesOf('curlAllowRule');
  const { window: page, control } = await relaunch({
    control: [
      settingsWith({}),
      { channel: IPC.dbMcpExecTools, response: list },
      setRules(allow, allow.patch.dbMcp.execRules),
    ],
  });
  await openExecPane(page);
  await page.click(t('settings-exec-rules-add-curl'));
  const input = page.locator('[data-testid="exec-rule-targets"] input');
  await input.fill('a/b');
  await input.press('Enter');
  await expect(page.locator(t('exec-rule-target-error'))).toBeVisible();
  await expect(page.locator(t('exec-rule-save'))).toBeDisabled();
  await page.click(t('exec-rule-close'));
  await page.click(t('confirm-dialog-confirm'));

  await addRule(page, 'curl', {
    action: 'allow',
    target: '127.0.0.1',
    verbs: ['POST'],
    effects: ['*'],
  });
  await expect
    .poll(() => control.log().find((e) => e.channel === IPC.settingsSet)?.args)
    .toEqual(allow);
  await expect(page.locator(t('settings-exec-rule-curl'))).toContainText('127.0.0.1');
});

// Backend half: dbmcpflow TestExecTool/defaultDeny, the same patch.
test('contract: a default select sends the settings the backend enforces', async ({ relaunch }) => {
  const list = contract<Tools>('dbmcp-exec', 'cliList');
  const patch = contract<DefaultsPatch>('dbmcp-exec', 'args:SettingsService.Set#defaultDeny');
  const { window: page, control } = await relaunch({
    control: [
      settingsWith({}),
      { channel: IPC.dbMcpExecTools, response: list },
      {
        channel: IPC.settingsSet,
        args: patch,
        response: {
          ...defaultSettings,
          dbMcp: { ...base, execDefaults: patch.patch.dbMcp.execDefaults },
        },
      },
    ],
  });
  await openExecPane(page);
  await page.click(t('settings-exec-default-kubectl-destructive-deny'));
  await expect
    .poll(() => control.log().find((e) => e.channel === IPC.settingsSet)?.args)
    .toEqual(patch);
  await expectOn(page.locator(t('settings-exec-default-kubectl-destructive-deny')));
});

test('contract: a review switch sends the dbMcp.execReview the backend enforces', async ({
  relaunch,
}) => {
  const list = contract<Tools>('dbmcp-exec', 'cliList');
  const patch = contract<{ patch: { dbMcp: { execReview: Record<string, unknown> } } }>(
    'exec-review',
    'args:SettingsService.Set#review',
  );
  const { window: page, control } = await relaunch({
    control: [
      settingsWith({}),
      { channel: IPC.dbMcpExecTools, response: list },
      {
        channel: IPC.settingsSet,
        args: patch,
        response: {
          ...defaultSettings,
          dbMcp: { ...base, execReview: patch.patch.dbMcp.execReview },
        },
      },
    ],
  });
  await openExecPane(page);
  await page.click(t('settings-exec-review-curl-read'));
  await expect
    .poll(() => control.log().find((e) => e.channel === IPC.settingsSet)?.args)
    .toEqual(patch);
  await expect(page.locator(t('settings-exec-review-curl-read'))).toBeChecked();
});

test('every effect denied with no allow rule warns that all commands are refused', async ({
  relaunch,
}) => {
  const list = contract<Tools>('dbmcp-exec', 'cliList');
  const denied = { read: 'deny', write: 'deny', destructive: 'deny' };
  const { window: page } = await relaunch({
    control: [
      settingsWith({ execDefaults: { kubectl: denied } }),
      { channel: IPC.dbMcpExecTools, response: list },
    ],
  });
  await openExecPane(page);
  await expect(page.locator(t('settings-exec-no-allow-kubectl'))).toBeVisible();
  await expect(page.locator(t('settings-exec-no-allow-curl'))).toBeHidden();
});

// Backend half: dbmcpflow TestExecTool/rulesInvalid.
test('unreadable stored rules show an error', async ({ relaunch }) => {
  const list = contract<Tools>('dbmcp-exec', 'cliList');
  const { window: page } = await relaunch({
    control: [
      settingsWith({ execRulesInvalid: true }),
      { channel: IPC.dbMcpExecTools, response: list },
    ],
  });
  await openExecPane(page);
  await expect(page.locator(t('settings-exec-rules-invalid'))).toBeVisible();
});

// Backend half: dbmcpflow TestExecTool/unknownDeny, the same patch.
test('contract: the unknown-command control sends execUnknown deny', async ({ relaunch }) => {
  const list = contract<Tools>('dbmcp-exec', 'cliList');
  const deny = contract<unknown>('dbmcp-exec', 'args:SettingsService.Set#execUnknown');
  const { window: page, control } = await relaunch({
    control: [
      settingsWith({}),
      { channel: IPC.dbMcpExecTools, response: list },
      {
        channel: IPC.settingsSet,
        response: { ...defaultSettings, dbMcp: { ...base, execUnknown: 'deny' } },
      },
    ],
  });
  await openExecPane(page);
  await expectOn(page.locator(t('settings-db-mcp-exec-unknown-ask')));
  await page.click(t('settings-db-mcp-exec-unknown-deny'));
  await expect
    .poll(() => control.log().find((e) => e.channel === IPC.settingsSet)?.args)
    .toEqual(deny);
  await expectOn(page.locator(t('settings-db-mcp-exec-unknown-deny')));
});
