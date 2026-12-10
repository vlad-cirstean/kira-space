import { expect, test } from './fixtures';
import { adeFixture, openPlan } from './support/adeV2';
import { contract } from './support/contract';
import { IPC } from './support/ipcChannels';

// Capture box and the Add popover on the committed fixtures.

const createIssueArgs = contract<Record<string, unknown>>(
  'link-intake',
  'args:AdeTaskService.CreateTask#githubIssue',
);
const captureLinkArgs = contract<Record<string, unknown>>(
  'link-intake',
  'args:AdeTaskService.CaptureTask#githubLink',
);

interface TaskFx {
  id: string;
  [key: string]: unknown;
}

function visibleTask(): TaskFx {
  return { ...adeFixture<TaskFx>('task'), id: 'T_deps' };
}

test('Enter in the capture box adds a task to Later and confirms it', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskCaptureTask, response: visibleTask() },
  ]);
  const input = page.locator('[data-testid="ade-capture"]');
  await input.fill('Rate limit exports');
  await input.press('Enter');
  await expect(page.locator('[data-testid="ade-capture-note"]')).toHaveText('Added to later');
  await expect(input).toHaveValue('');
  expect(control.log().find((e) => e.channel === IPC.adeTaskCaptureTask)?.args).toEqual({
    title: 'Rate limit exports',
    day: null,
  });
});

test('a pasted GitHub link goes to the backend as typed', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskCaptureTask, response: visibleTask() },
  ]);
  const input = page.locator('[data-testid="ade-capture"]');
  await input.fill(String(captureLinkArgs.title));
  await input.press('Enter');
  await expect
    .poll(() => control.log().filter((e) => e.channel === IPC.adeTaskCaptureTask))
    .toHaveLength(1);
  expect(control.log().find((e) => e.channel === IPC.adeTaskCaptureTask)?.args).toEqual(
    captureLinkArgs,
  );
});

test('a GitHub link with no title adds the task', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskCreateTask, response: visibleTask() },
  ]);
  await page.locator('[data-testid="ade-add"]').click();
  await expect(page.locator('[data-testid="ade-nw-add"]')).toBeDisabled();
  await page.locator('[data-testid="ade-nw-link"]').fill(String(createIssueArgs.linkText));
  await expect(page.locator('[data-testid="ade-nw-add"]')).toBeEnabled();
  await page.locator('[data-testid="ade-nw-add"]').click();
  await expect
    .poll(() => control.log().filter((e) => e.channel === IPC.adeTaskCreateTask))
    .toHaveLength(1);
  expect(control.log().find((e) => e.channel === IPC.adeTaskCreateTask)?.args).toEqual(
    createIssueArgs,
  );
  await expect(page.locator('[data-testid="ade-add-popover"]')).toHaveCount(0);
});

test('New task lands today without repos and selects it', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskCreateTask, response: visibleTask() },
  ]);
  await page.locator('[data-testid="ade-add"]').click();
  await page.locator('[data-testid="ade-nw-title"]').fill('Export CSV');
  await page.locator('[data-testid="ade-nw-link"]').fill('PAY-77');
  await expect(page.locator('[data-testid="ade-nw-repo"]')).toHaveCount(0);
  await expect(page.locator('[data-testid="ade-nw-base"]')).toHaveCount(0);
  await page.locator('[data-testid="ade-nw-add"]').click();
  await expect
    .poll(() => control.log().filter((e) => e.channel === IPC.adeTaskCreateTask))
    .toHaveLength(1);
  expect(control.log().find((e) => e.channel === IPC.adeTaskCreateTask)?.args).toEqual({
    title: 'Export CSV',
    jira: null,
    linkText: 'PAY-77',
    hostUrl: '',
    notes: '',
    codeRepoIds: [],
    workflowId: '',
    bases: {},
    day: '2026-09-22',
    kind: 'task',
  });
  await expect(page.locator('[data-testid="ade-add-popover"]')).toHaveCount(0);
  await expect(page.locator('[data-testid="ade-task"][data-task-id="T_deps"]')).toHaveAttribute(
    'data-selected',
    'true',
  );
});

test('Existing branch searches every repo and adds the picked one', async ({ relaunch }) => {
  const added = { ...adeFixture<{ task: TaskFx }>('add-existing-branch') };
  added.task = visibleTask();
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskCandidateBranches, response: adeFixture('candidates') },
    { channel: IPC.adeTaskAddExistingBranch, response: added },
  ]);
  await page.locator('[data-testid="ade-add"]').click();
  await page.locator('[data-testid="ade-add-tab-branch"]').click();
  await page.locator('[data-testid="ade-branch-search"]').fill('invoice');
  const rows = page.locator('[data-testid^="ade-branch-option-"]');
  await expect(rows).toHaveCount(1);
  await expect(rows.first()).toContainText('You');
  await expect(rows.first()).toContainText('web-app');
  await rows.first().click();
  await expect
    .poll(() => control.log().filter((e) => e.channel === IPC.adeTaskAddExistingBranch))
    .toHaveLength(1);
  expect(control.log().find((e) => e.channel === IPC.adeTaskAddExistingBranch)?.args).toEqual({
    codeRepoId: 'repo-web-app',
    name: 'fix/invoice-rounding',
    taskId: '',
  });
});

test('the branch list shows 50 candidates and Show more reveals the rest', async ({ relaunch }) => {
  const base = adeFixture<{ branches: Record<string, unknown>[] }>('candidates');
  const template = base.branches[0] ?? {};
  const branches = Array.from({ length: 60 }, (_, i) => ({
    ...template,
    name: `feat/bulk-${String(i).padStart(2, '0')}`,
  }));
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskCandidateBranches, response: { ...base, branches } },
  ]);
  await page.locator('[data-testid="ade-add"]').click();
  await page.locator('[data-testid="ade-add-tab-branch"]').click();
  const rows = page.locator('[data-testid^="ade-branch-option-"]');
  await expect(rows).toHaveCount(50);
  await page.locator('[data-testid="ade-branch-more"]').click();
  await expect(rows).toHaveCount(60);
});

test('a refused link shows the backend error and keeps the popover open', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    {
      channel: IPC.adeTaskCreateTask,
      error: {
        code: 'E_BAD_REQUEST',
        message: 'Not an issue or pull request link, or a Jira key.',
      },
    },
  ]);
  await page.locator('[data-testid="ade-add"]').click();
  await page.locator('[data-testid="ade-nw-title"]').fill('Export CSV');
  await page.locator('[data-testid="ade-nw-link"]').fill('https://ci.example.com/job/BUILD-42');
  await page.locator('[data-testid="ade-nw-add"]').click();
  await expect(page.locator('[data-testid="ade-add-error"]')).toContainText(
    'Not an issue or pull request',
  );
  await expect(page.locator('[data-testid="ade-add-popover"]')).toBeVisible();
});
