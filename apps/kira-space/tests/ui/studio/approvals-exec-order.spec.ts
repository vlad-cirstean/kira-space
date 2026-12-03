import type { ApprovalItem } from '@shared/domain/approvals';
import { liveItem, pushApprovals } from '@workbench/testing/ui/approvals';
import { expect, studioTest as test } from '../fixtures';
import { contract } from '../support/contract';

// Contracts dbmcp-exec-cli, dbmcp-exec, ade-git-exec. Backend half: the flow tests' cardOrder checks. The card
// lists the facts in wire order: the target first, then the main command, then flags by importance. Every fact
// shows once.

const t = (id: string) => `[data-testid="${id}"]`;

const CASES: { file: string; key: string; order: string[] }[] = [
  {
    file: 'dbmcp-exec-cli',
    key: 'dockerRunMount',
    order: ['action', 'image', 'command', 'ports', 'env', 'mounts', 'autoRemove'],
  },
  {
    file: 'dbmcp-exec-cli',
    key: 'cardOrderDockerExec',
    order: ['action', 'container', 'command', 'env', 'workdir', 'user'],
  },
  {
    file: 'dbmcp-exec-cli',
    key: 'cardOrderDockerLogs',
    order: ['action', 'container', 'tail', 'since', 'timestamps'],
  },
  { file: 'dbmcp-exec-cli', key: 'dockerRmForce', order: ['action', 'container', 'force'] },
  {
    file: 'dbmcp-exec-cli',
    key: 'ghMerge',
    order: ['action', 'pullRequest', 'mergeMethod', 'deleteBranch', 'autoMerge'],
  },
  {
    file: 'dbmcp-exec-cli',
    key: 'cardOrderGhAPI',
    order: ['action', 'endpoint', 'method', 'fields', 'paginate'],
  },
  {
    file: 'dbmcp-exec-cli',
    key: 'cardOrderGhList',
    order: ['action', 'state', 'author', 'limit', 'json'],
  },
  {
    file: 'dbmcp-exec',
    key: 'scale',
    order: ['action', 'resource', 'namespace', 'replicas'],
  },
  {
    file: 'dbmcp-exec',
    key: 'cardOrderKubectlGet',
    order: ['action', 'kind', 'selector', 'allNamespaces', 'output', 'showLabels'],
  },
  {
    file: 'dbmcp-exec',
    key: 'cardOrderKubectlExec',
    order: ['action', 'pod', 'namespace', 'container', 'command'],
  },
  { file: 'dbmcp-exec', key: 'cardOrderCurl', order: ['maxTime', 'followRedirects'] },
  {
    file: 'ade-git-exec',
    key: 'ApprovalsService.List#worktreeRemove',
    order: ['action', 'path', 'force'],
  },
];

for (const c of CASES) {
  test(`contract: ${c.key} lists its fields in card order`, async ({ relaunch }) => {
    const { window: page } = await relaunch({});
    await pushApprovals(page, [liveItem(contract<ApprovalItem>(c.file, c.key))]);
    await expect(page.locator(t('exec-approval-fields'))).toBeVisible();
    const ids = await page
      .locator(`${t('exec-approval-fields')} [data-field]`)
      .evaluateAll((els) => els.map((e) => e.getAttribute('data-field')));
    expect(ids).toEqual(c.order);
  });
}

test('contract: a docker run shows --rm as one pill with its hint on the same line', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({});
  await pushApprovals(page, [liveItem(contract<ApprovalItem>('dbmcp-exec-cli', 'dockerRunMount'))]);
  const pill = page.locator(t('exec-approval-field-autoRemove'));
  const hint = page.locator(`${t('exec-approval-options')} ${t('exec-approval-field-note')}`);
  await expect(hint).toHaveText('Its filesystem is lost when it stops.');
  const [a, b] = await Promise.all([pill.boundingBox(), hint.boundingBox()]);
  expect(a && b && Math.abs(a.y + a.height / 2 - (b.y + b.height / 2)) < a.height).toBe(true);
  await expect(page.locator(t('exec-approval-fields'))).not.toContainText('deleted on exit');
});

test('contract: a read-only mount is one badge and no note', async ({ relaunch }) => {
  const { window: page } = await relaunch({});
  await pushApprovals(page, [liveItem(contract<ApprovalItem>('dbmcp-exec-cli', 'dockerRunMount'))]);
  const first = page.locator(`${t('exec-approval-field-mounts')} [data-shape="mount"]`).first();
  await expect(first.locator(t('exec-mount-mode'))).toHaveText('ro');
  await expect(first.locator('.codicon-lock')).toHaveCount(1);
  await expect(
    page.locator(`${t('exec-approval-field-mounts')} ${t('exec-approval-field-note')}`),
  ).toHaveCount(1);
});

test('contract: a gh merge note never repeats a pill label', async ({ relaunch }) => {
  const { window: page } = await relaunch({});
  await pushApprovals(page, [liveItem(contract<ApprovalItem>('dbmcp-exec-cli', 'ghMerge'))]);
  const notes = await page.locator(t('exec-approval-field-note')).allTextContents();
  expect(notes).toHaveLength(3);
  for (const n of notes) {
    for (const l of ['Merge method', 'Delete branch', 'Auto-merge']) expect(n).not.toContain(l);
  }
});

test('contract: a kubectl get lists its scope pills before the display pills', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({});
  await pushApprovals(page, [
    liveItem(contract<ApprovalItem>('dbmcp-exec', 'cardOrderKubectlGet')),
  ]);
  await expect(page.locator(`${t('exec-approval-fields')} dt`)).toHaveText([
    'Selector',
    'Scope',
    'Output',
    'Display',
  ]);
});
