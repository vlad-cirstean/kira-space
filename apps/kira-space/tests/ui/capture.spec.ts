import { expect } from '@workbench/testing/ui/driver/expect';
import { webEval } from './fixtures';
import {
  calls,
  captureControl,
  changeRequestItem,
  emptyItem,
  githubIssueConfirmArgs,
  githubIssueItem,
  githubIssueResult,
  issueItem,
  laterResult,
  noBranchResult,
  readyArgs,
  t,
  captureTest as test,
  textItem,
  unmasked,
} from './support/capture';
import { IPC } from './support/ipcChannels';
import { emitWailsEvent } from './support/mockRuntime';

// UI half of captureflow/capture_test.go and adeflow/capturereview_test.go: renders
// tests/contract/capture.json and checks the keyboard model.

const CONFIRM_LATER = { channel: IPC.captureConfirm, response: laterResult };
const DISMISS = { channel: IPC.captureDismiss, response: null };

const today = () => {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
};

test('no radios or checkboxes; the hints show Later, Today and Close', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: captureControl(textItem) });
  await expect(page.locator(t('capture-title'))).toBeVisible();
  await expect(page.locator('[role="radio"]')).toHaveCount(0);
  await expect(page.locator('[role="checkbox"]')).toHaveCount(0);
  await expect(page.locator(t('capture-actions'))).toHaveCount(0);
  await expect(page.locator(t('capture-hint-later'))).toContainText('Later');
  await expect(page.locator(t('capture-hint-today'))).toContainText('⌘⏎');
  await expect(page.locator(t('capture-hint-today'))).toContainText('Today');
});

test('Enter adds to Later with the edited title', async ({ relaunch }) => {
  const { window: page, control } = await relaunch({
    control: captureControl(textItem, [CONFIRM_LATER]),
  });
  await expect(page.locator(t('capture-label'))).toHaveCount(0);
  const title = page.locator(t('capture-title'));
  await expect(title).toHaveValue(textItem.title);
  await title.fill('Edited title');
  await page.keyboard.press('Enter');
  await expect.poll(() => calls(control, IPC.captureConfirm)).toHaveLength(1);
  expect(calls(control, IPC.captureConfirm)[0]?.args).toMatchObject({
    itemId: textItem.id,
    title: 'Edited title',
    day: null,
  });
});

test('CmdOrCtrl+Enter adds to Today', async ({ relaunch }) => {
  const { window: page, control } = await relaunch({
    control: captureControl(textItem, [CONFIRM_LATER]),
  });
  await page.keyboard.press('Meta+Enter');
  await expect.poll(() => calls(control, IPC.captureConfirm)).toHaveLength(1);
  expect(calls(control, IPC.captureConfirm)[0]?.args).toMatchObject({ day: today() });
});

test('Shift+Enter and Alt+Enter add nothing', async ({ relaunch }) => {
  const { window: page, control } = await relaunch({
    control: captureControl(textItem, [CONFIRM_LATER]),
  });
  await expect(page.locator(t('capture-title'))).toBeVisible();
  await page.keyboard.press('Shift+Enter');
  await page.keyboard.press('Alt+Enter');
  await expect(page.locator(t('capture-window'))).toBeVisible();
  expect(calls(control, IPC.captureConfirm)).toHaveLength(0);
});

test('a PR shows its label and the review note, and adds to Today', async ({ relaunch }) => {
  const { window: page, control } = await relaunch({
    control: captureControl(changeRequestItem, [CONFIRM_LATER]),
  });
  await expect(page.locator(t('capture-label'))).toHaveText('PR #7 acme/api');
  await expect(page.locator(t('capture-text'))).toHaveText(changeRequestItem.text);
  await expect(page.locator(t('capture-review'))).toBeVisible();
  await page.keyboard.press('Meta+Enter');
  await expect.poll(() => calls(control, IPC.captureConfirm)).toHaveLength(1);
  expect(calls(control, IPC.captureConfirm)[0]?.args).toMatchObject({
    itemId: changeRequestItem.id,
    day: today(),
  });
});

test('an issue shows its label without the review note', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: captureControl(issueItem) });
  await expect(page.locator(t('capture-label'))).toHaveText(issueItem.label);
  await expect(page.locator(t('capture-review'))).toHaveCount(0);
});

test('a GitHub issue shows its label; Enter adds it to Later', async ({ relaunch }) => {
  const { window: page, control } = await relaunch({
    control: captureControl(githubIssueItem, [
      { channel: IPC.captureConfirm, response: githubIssueResult },
    ]),
  });
  await expect(page.locator(t('capture-label'))).toHaveText(githubIssueItem.label);
  await expect(page.locator(t('capture-review'))).toHaveCount(0);
  await page.keyboard.press('Enter');
  await expect.poll(() => calls(control, IPC.captureConfirm)).toHaveLength(1);
  expect(calls(control, IPC.captureConfirm)[0]?.args).toMatchObject({
    ...unmasked(githubIssueConfirmArgs),
    itemId: githubIssueItem.id,
  });
});

test('the selection covers the whole title on open', { tag: '@web' }, async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: captureControl(githubIssueItem) });
  const title = page.locator(t('capture-title'));
  await expect(title).toBeFocused();
  const sel = await webEval(title, (el: HTMLInputElement) => [
    el.selectionStart,
    el.selectionEnd,
    el.value.length,
  ]);
  expect(sel).toEqual([0, githubIssueItem.title.length, githubIssueItem.title.length]);
});

test('the title is focused and selected on open; a key replaces it', async ({ relaunch }) => {
  const { window: page, control } = await relaunch({ control: captureControl(githubIssueItem) });
  const title = page.locator(t('capture-title'));
  await expect(title).toBeFocused();
  // The key replaces the whole value, so the whole value was selected.
  await page.keyboard.type('x');
  await expect(title).toHaveValue('x');
  await expect.poll(() => calls(control, IPC.captureReady)).toHaveLength(1);
  const ready = calls(control, IPC.captureReady)[0]?.args as Record<string, unknown>;
  expect(Object.keys(ready)).toEqual(Object.keys(readyArgs));
  expect(ready.windowKey).toBeTruthy();
});

test('a pushed item refocuses its title, and a key replaces it', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: captureControl(githubIssueItem) });
  const title = page.locator(t('capture-title'));
  await expect(title).toBeFocused();
  await title.press('Tab');
  await expect(title).not.toBeFocused();
  // Contract ids are masked, so a pushed item needs its own.
  await emitWailsEvent(page, IPC.captureItem, { ...githubIssueItem, id: 'pushed-item' });
  await expect(title).toBeFocused();
  await page.keyboard.type('x');
  await expect(title).toHaveValue('x');
});

test('the selection covers the whole title of a pushed item', { tag: '@web' }, async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: captureControl(textItem) });
  const title = page.locator(t('capture-title'));
  await page.keyboard.type('x');
  await webEval(title, (el: HTMLInputElement) => el.blur());
  await expect(title).not.toBeFocused();
  // Contract ids are masked, so a pushed item needs its own.
  await emitWailsEvent(page, IPC.captureItem, { ...githubIssueItem, id: 'pushed-item' });
  await expect(title).toBeFocused();
  await expect(title).toHaveValue(githubIssueItem.title);
  const sel = await webEval(title, (el: HTMLInputElement) => [el.selectionStart, el.selectionEnd]);
  expect(sel).toEqual([0, githubIssueItem.title.length]);
});

test('a branch that could not be added shows the notice; Enter closes without a second add', async ({
  relaunch,
}) => {
  const { window: page, control } = await relaunch({
    control: captureControl(changeRequestItem, [
      { channel: IPC.captureConfirm, response: noBranchResult },
      DISMISS,
    ]),
  });
  await page.keyboard.press('Enter');
  await expect(page.locator(t('capture-notice'))).toContainText('without its branch');
  await expect(page.locator(t('capture-review'))).toHaveCount(0);
  await page.keyboard.press('Enter');
  await expect.poll(() => calls(control, IPC.captureDismiss)).toHaveLength(1);
  expect(calls(control, IPC.captureConfirm)).toHaveLength(1);
});

test('Escape dismisses', async ({ relaunch }) => {
  const { window: page, control } = await relaunch({
    control: captureControl(textItem, [DISMISS]),
  });
  await page.keyboard.press('Escape');
  await expect.poll(() => calls(control, IPC.captureDismiss)).toHaveLength(1);
});

test('an empty clipboard shows the empty state and Enter dismisses', async ({ relaunch }) => {
  const { window: page, control } = await relaunch({
    control: captureControl(emptyItem, [DISMISS]),
  });
  await expect(page.locator(t('capture-empty'))).toBeVisible();
  await expect(page.locator(t('capture-title'))).toHaveCount(0);
  await page.keyboard.press('Enter');
  await expect.poll(() => calls(control, IPC.captureDismiss)).toHaveLength(1);
  expect(calls(control, IPC.captureConfirm)).toHaveLength(0);
});

test('a pushed item replaces the content', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: captureControl(textItem) });
  await emitWailsEvent(page, IPC.captureItem, changeRequestItem);
  await expect(page.locator(t('capture-label'))).toHaveText('PR #7 acme/api');
});

test('a failed confirm keeps the popup open and shows the error', async ({ relaunch }) => {
  const { window: page } = await relaunch({
    control: captureControl(textItem, [
      {
        channel: IPC.captureConfirm,
        error: {
          code: 'E_INTERNAL',
          message: 'The task could not be added.',
        },
      },
    ]),
  });
  await page.keyboard.press('Enter');
  await expect(page.locator(t('capture-error'))).toContainText('could not be added');
  await expect(page.locator(t('capture-window'))).toBeVisible();
});
