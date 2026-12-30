import { expect, settle, test, type UiLocator, type UiPage } from './fixtures';
import { adeFixture, openPlan } from './support/adeV2';
import { contract } from './support/contract';
import { IPC } from './support/ipcChannels';
import type { ControlMockHandle } from './support/mockRuntime';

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

/** The args of the one call on channel, once it arrives. */
async function sentOnce(control: ControlMockHandle, channel: string): Promise<unknown> {
  await expect.poll(() => control.log().filter((e) => e.channel === channel)).toHaveLength(1);
  return control.log().find((e) => e.channel === channel)?.args;
}

function visibleTask(): TaskFx {
  return { ...adeFixture<TaskFx>('task'), id: 'T_deps' };
}

type Relaunch = Parameters<typeof openPlan>[0];

/** The plan with channel answering a call with the visible task. */
const planAnswering = (relaunch: Relaunch, channel: string) =>
  openPlan(relaunch, [{ channel, response: visibleTask() }]);

/** Types text in the capture box and presses Enter; returns the box. */
async function captureText(page: UiPage, text: string): Promise<UiLocator> {
  const input = page.locator('[data-testid="ade-capture"]');
  await input.fill(text);
  await input.press('Enter');
  return input;
}

test('Enter in the capture box adds a task to Later and confirms it', async ({ relaunch }) => {
  const { window: page, control } = await planAnswering(relaunch, IPC.adeTaskCaptureTask);
  const input = await captureText(page, 'Rate limit exports');
  await expect(page.locator('[data-testid="ade-capture-note"]')).toHaveText('Added to later');
  await expect(input).toHaveValue('');
  expect(await sentOnce(control, IPC.adeTaskCaptureTask)).toEqual({
    title: 'Rate limit exports',
    day: null,
  });
});

test('a pasted GitHub link goes to the backend as typed', async ({ relaunch }) => {
  const { window: page, control } = await planAnswering(relaunch, IPC.adeTaskCaptureTask);
  await captureText(page, String(captureLinkArgs.title));
  expect(await sentOnce(control, IPC.adeTaskCaptureTask)).toEqual(captureLinkArgs);
});

test('a GitHub link with no title adds the task', async ({ relaunch }) => {
  const { window: page, control } = await planAnswering(relaunch, IPC.adeTaskCreateTask);
  await page.locator('[data-testid="ade-add"]').click();
  await expect(page.locator('[data-testid="ade-nw-add"]')).toBeDisabled();
  await page.locator('[data-testid="ade-nw-link"]').fill(String(createIssueArgs.linkText));
  await expect(page.locator('[data-testid="ade-nw-add"]')).toBeEnabled();
  await page.locator('[data-testid="ade-nw-add"]').click();
  expect(await sentOnce(control, IPC.adeTaskCreateTask)).toEqual(createIssueArgs);
  await expect(page.locator('[data-testid="ade-add-popover"]')).toHaveCount(0);
});

test('New task lands today without repos and selects it', async ({ relaunch }) => {
  const { window: page, control } = await planAnswering(relaunch, IPC.adeTaskCreateTask);
  await page.locator('[data-testid="ade-add"]').click();
  await page.locator('[data-testid="ade-nw-title"]').fill('Export CSV');
  await page.locator('[data-testid="ade-nw-link"]').fill('PAY-77');
  await expect(page.locator('[data-testid="ade-nw-repo"]')).toHaveCount(0);
  await expect(page.locator('[data-testid="ade-nw-base"]')).toHaveCount(0);
  await page.locator('[data-testid="ade-nw-add"]').click();
  expect(await sentOnce(control, IPC.adeTaskCreateTask)).toEqual({
    title: 'Export CSV',
    jira: null,
    linkText: 'PAY-77',
    hostUrl: '',
    notes: '',
    codeRepoIds: [],
    bases: {},
    day: '2026-09-22',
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
  expect(await sentOnce(control, IPC.adeTaskAddExistingBranch)).toEqual({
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

test('a press outside closes the add popover and reopening shows the text', async ({
  relaunch,
}) => {
  const { window: page, control } = await openPlan(relaunch, []);
  const add = page.locator('[data-testid="ade-add"]');
  const popover = page.locator('[data-testid="ade-add-popover"]');
  const title = page.locator('[data-testid="ade-nw-title"]');
  const link = page.locator('[data-testid="ade-nw-link"]');
  const notes = page.locator('[data-testid="ade-nw-notes"]');
  await add.click();
  await title.fill('Export CSV');
  await link.fill('PAY-204');
  await notes.locator('[data-testid="editor"]').click();
  await page.keyboard.type('half a thought');

  const outside = [
    '[data-testid="mode-tab"][data-mode="ade"]',
    '[data-testid="titlebar-app-title"]',
    '[data-testid="ade-card"][data-task-id="T_cart"] [data-testid="ade-card-head"]',
    '[data-testid="status-bar"]',
  ];
  for (const target of outside) {
    await page.locator(target).click({ position: { x: 4, y: 4 } });
    await expect(popover).toHaveCount(0);
    await add.click();
    await expect(title).toHaveValue('Export CSV');
    await expect(link).toHaveValue('PAY-204');
    await expect(notes).toContainText('half a thought');
  }

  await add.click();
  await expect(popover).toHaveCount(0);
  await settle(page, 'a reopening would draw in the next frame');
  await expect(popover).toHaveCount(0);
  expect(control.log().filter((e) => e.channel === IPC.adeTaskCreateTask)).toHaveLength(0);
});
