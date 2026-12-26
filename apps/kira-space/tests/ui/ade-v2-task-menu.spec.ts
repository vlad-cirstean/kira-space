import { otherDriver } from '@workbench/testing/ui/driver/web';
import { expect, test, type UiPage } from './fixtures';
import { adeBoard, adeCard as card, menuItem as item, openPlan, selectTask } from './support/adeV2';
import { t } from './support/capture';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';
import { stubClipboard } from './support/logSpecs';

// The task context menu: right-click, Shift+F10 and the panel's More button.

async function menuIds(page: UiPage): Promise<string[]> {
  const items = page.locator(`${t('context-menu')} [data-testid^="menu-item-"]`);
  return Promise.all(
    (await items.all()).map(async (e) => ((await e.getAttribute('data-testid')) ?? '').slice(10)),
  );
}

test('Kind No git tracking, Copy task id and Archive call their backends', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch);
  const written = await stubClipboard(page);
  const open = () =>
    page.locator(card('T_alerts')).click({ button: 'right', position: { x: 60, y: 30 } });

  await open();
  await page.locator(item('ade-task-kind')).click();
  await page.locator(item('ade-task-kind-parked')).click();
  await expect.poll(() => calls(control, IPC.adeTaskUpdateTask)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskUpdateTask)[0]?.args).toMatchObject({
    taskId: 'T_alerts',
    patch: { kind: 'parked' },
  });

  await open();
  await page.locator(item('ade-task-copy')).click();
  await page.locator(item('ade-task-copy-id')).click();
  await expect.poll(written).toEqual(['T_alerts']);

  await open();
  await page.locator(item('ade-task-archive')).click();
  await expect.poll(() => calls(control, IPC.adeTaskArchiveRisk)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskArchiveRisk)[0]?.args).toEqual({ taskId: 'T_alerts' });
});

test('a review item gets the same menu as a task, with Kind on Review', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await page.locator(t('ade-load-all')).click();
  await page.locator(card('R_sara')).scrollIntoViewIfNeeded();
  await page.locator(`${card('R_sara')} ${t('ade-card-head')}`).click({ button: 'right' });
  await expect(page.locator(t('context-menu'))).toBeVisible();
  const ids = await menuIds(page);
  for (const id of [
    'ade-task-sessions',
    'ade-task-archive',
    'ade-task-rename',
    'ade-task-estimate',
    'ade-task-done',
    'ade-task-plan',
    'ade-task-kind',
    'ade-task-backlog',
  ])
    expect(ids).toContain(id);
  expect(ids).not.toContain('ade-task-park');
  expect(ids).not.toContain('ade-task-make-task');
});

interface Converted {
  kind: string;
  owner: string;
}

// Contract ade-review-convert, backend half: adeflow TestReviewConvert.
test('contract: Convert to work item sends the backend patch', async ({ relaunch }) => {
  const args = contract<{ patch: unknown }>('ade-review-convert', 'args:AdeTaskService.UpdateTask');
  const { window: page, control } = await openPlan(relaunch);
  await page.locator(t('ade-load-all')).click();
  await page.locator(card('R_sara')).scrollIntoViewIfNeeded();
  await page.locator(`${card('R_sara')} ${t('ade-card-head')}`).click({ button: 'right' });
  await expect(page.locator(item('ade-task-review'))).toHaveCount(0);
  await page.locator(item('ade-task-kind')).click();
  await page.locator(item('ade-task-kind-task')).click();
  await expect.poll(() => calls(control, IPC.adeTaskUpdateTask)).toHaveLength(1);
  const sent = calls(control, IPC.adeTaskUpdateTask)[0]?.args;
  expect(sent).toMatchObject({ taskId: 'R_sara' });
  expect((sent as { patch: unknown }).patch).toEqual(args.patch);
});

test('contract: a converted review renders as a normal task', async ({ relaunch }) => {
  const task = contract<Converted>('ade-review-convert', 'AdeTaskService.UpdateTask#converted');
  const branch = contract<{ kind: string }>(
    'ade-review-convert',
    'AdeTaskService.Branch#converted',
  );
  const { window: page } = await openPlan(relaunch, [
    {
      channel: IPC.adeTaskBoard,
      response: adeBoard((b) => {
        const tk = b.tasks.find((x) => x.id === 'R_sara');
        const br = b.branches.find((x) => x.id === 'b_sara');
        if (!tk || !br) throw new Error('fixture review missing');
        Object.assign(tk, { kind: task.kind, owner: task.owner });
        Object.assign(br, { kind: branch.kind });
        // An undated task sits on the Later tab, so date the converted one to keep it on Plan.
        (b.plan as { day: Record<string, string> }).day.R_sara = '2026-09-25';
      }),
    },
  ]);
  await page.locator(t('ade-load-all')).click();
  await page.locator(card('R_sara')).scrollIntoViewIfNeeded();
  const head = page.locator(`${card('R_sara')} ${t('ade-card-head')}`);
  await expect(head).toBeVisible();
  await head.click({ button: 'right' });
  await expect(page.locator(item('ade-task-kind'))).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.locator(t('ade-panel-review-note'))).toHaveCount(0);
});

test('Shift+F10 on the card head and the panel More button open it', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await page.locator(`${card('T_bill')} ${t('ade-card-head')}`).focus();
  await page.keyboard.press('Shift+F10');
  await expect(page.locator(item('ade-task-sessions'))).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.locator(t('context-menu'))).toHaveCount(0);

  await page.keyboard.press('ContextMenu');
  await expect(page.locator(item('ade-task-sessions'))).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.locator(t('context-menu'))).toHaveCount(0);

  await page.locator(t('ade-panel-more')).click();
  await expect(page.locator(item('ade-task-sessions'))).toBeVisible();
});

test('the panel head opens the task menu from a focused control', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await selectTask(page, 'T_cart');
  const title = page.locator(t('ade-panel-title'));
  // A browser turns the menu keys into its right-click event itself; a synthetic press does not.
  if (otherDriver(page)) await title.press('Shift+F10');
  else await title.click({ button: 'right' });
  await expect(page.locator(item('ade-task-archive'))).toBeVisible();
});
