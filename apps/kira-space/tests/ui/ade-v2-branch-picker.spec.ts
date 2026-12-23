import type { UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import { test } from './fixtures';
import { adeFixture, openPlan } from './support/adeV2';
import { t } from './support/capture';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';

// The Add popover's branch search. Contract branch-picker; backend half adeflow TestBranchPicker
// and TestReadLinkText.

const option = (name: string) => t(`ade-branch-option-${name}`);
const ROWS = '[data-testid^="ade-branch-option-"]';

const candidates = contract<{ branches: unknown[] }>(
  'branch-picker',
  'AdeTaskService.CandidateBranches#all',
);
const pickedArgs = contract<Record<string, unknown>>(
  'branch-picker',
  'args:AdeTaskService.AddExistingBranch#picked',
);
const issueReading = contract<{ label: string }>(
  'branch-picker',
  'AdeTaskService.ReadLinkText#issue',
);
const newFromArgs = contract<{ linkText: string }>(
  'branch-picker',
  'args:AdeTaskService.CreateTask#fromBranchSearch',
);

const task = () => ({ ...adeFixture<Record<string, unknown>>('task'), id: 'T_deps' });
const added = () => ({ ...adeFixture<{ task: unknown }>('add-existing-branch'), task: task() });

const listing = { channel: IPC.adeTaskCandidateBranches, response: candidates };
const issueRead = { channel: IPC.adeTaskReadLinkText, response: issueReading };

async function openBranchTab(page: UiPage): Promise<void> {
  await page.locator(t('ade-add')).click();
  await page.locator(t('ade-add-tab-branch')).click();
}

test('the branch search is focused on open and lists readable rows', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [listing]);
  await openBranchTab(page);
  await expect(page.locator(t('ade-branch-search'))).toBeFocused();
  const rows = page.locator(ROWS);
  await expect(rows).toHaveCount(5);
  await expect(rows.first()).toContainText('feat/current');
  await expect(rows.first()).toContainText('Current');
  await expect(page.locator(option('feat/tracked'))).toContainText('origin/feat/tracked');
  await expect(page.locator(option('feat/remote'))).toContainText('Remote only');
});

test('fuzzy filter ranks and highlights', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [listing]);
  await openBranchTab(page);
  await page.locator(t('ade-branch-search')).fill('trck');
  await expect(page.locator(ROWS).first()).toHaveAttribute(
    'data-testid',
    'ade-branch-option-feat/tracked',
  );
  await expect(page.locator(option('feat/tracked')).locator('mark').first()).toBeVisible();
  await page.locator(t('ade-branch-search')).fill('sara');
  await expect(page.locator(ROWS)).toHaveCount(1);
  await expect(page.locator(option('feat/theirs'))).toBeVisible();
});

test('arrows and Enter pick; args equal the contract', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, [
    listing,
    { channel: IPC.adeTaskAddExistingBranch, response: added() },
  ]);
  await openBranchTab(page);
  await page.locator(t('ade-branch-search')).fill('trck');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Enter');
  await expect.poll(() => calls(control, IPC.adeTaskAddExistingBranch)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskAddExistingBranch)[0]?.args).toEqual(pickedArgs);
});

test('Esc clears the query, a second Esc closes', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [listing]);
  await openBranchTab(page);
  const search = page.locator(t('ade-branch-search'));
  await search.fill('trck');
  await page.keyboard.press('Escape');
  await expect(search).toHaveValue('');
  await expect(page.locator(t('ade-add-popover'))).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.locator(t('ade-add-popover'))).toHaveCount(0);
});

test('a picked branch comes first next time and the list refetches in view', async ({
  relaunch,
}) => {
  const { window: page, control } = await openPlan(relaunch, [
    listing,
    { channel: IPC.adeTaskAddExistingBranch, response: added() },
  ]);
  await openBranchTab(page);
  await page.locator(option('feat/theirs')).click();
  await expect.poll(() => calls(control, IPC.adeTaskAddExistingBranch)).toHaveLength(1);
  await expect(page.locator(t('ade-add-popover'))).toHaveCount(0);
  const before = calls(control, IPC.adeTaskCandidateBranches).length;
  await openBranchTab(page);
  // The current branch leads, then the recent pick, ahead of the listing order.
  await expect(page.locator(ROWS).nth(1)).toHaveAttribute(
    'data-testid',
    'ade-branch-option-feat/theirs',
  );
  await expect
    .poll(() => calls(control, IPC.adeTaskCandidateBranches).length)
    .toBeGreaterThan(before);
});

test('an issue link offers a new task', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, [
    listing,
    issueRead,
    { channel: IPC.adeTaskCreateTask, response: task() },
  ]);
  await openBranchTab(page);
  await page.locator(t('ade-branch-search')).fill(newFromArgs.linkText);
  await expect(page.locator(t('ade-branch-intake'))).toContainText(issueReading.label);
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Enter');
  await expect.poll(() => calls(control, IPC.adeTaskCreateTask)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskCreateTask)[0]?.args).toMatchObject(newFromArgs);
});

test('a failed listing shows the error, not an empty list', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    {
      channel: IPC.adeTaskCandidateBranches,
      error: { code: 'E_INTERNAL', message: 'git is not available' },
    },
  ]);
  await openBranchTab(page);
  await expect(page.locator(t('ade-branch-failed'))).toContainText('git is not available');
  await expect(page.locator(t('ade-branch-empty'))).toHaveCount(0);
});

test('New task: title focused on open; Enter adds; link reading shows', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, [
    issueRead,
    { channel: IPC.adeTaskCreateTask, response: task() },
  ]);
  await page.locator(t('ade-add')).click();
  await expect(page.locator(t('ade-nw-title'))).toBeFocused();
  await page.locator(t('ade-nw-link')).fill(newFromArgs.linkText);
  await expect(page.locator(t('ade-nw-link-reading'))).toHaveText(issueReading.label);
  await page.locator(t('ade-nw-title')).fill('Export CSV');
  await page.locator(t('ade-nw-title')).press('Enter');
  await expect.poll(() => calls(control, IPC.adeTaskCreateTask)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskCreateTask)[0]?.args).toMatchObject({
    title: 'Export CSV',
    linkText: newFromArgs.linkText,
  });
});
