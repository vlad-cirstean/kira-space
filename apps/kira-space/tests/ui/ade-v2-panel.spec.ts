import { expect, part, test, type UiPage } from './fixtures';
import { adeBoard, adeFixture, openBranchRow, openBranchTip, openPlan } from './support/adeV2';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';
import { addLine, openCard } from './support/links';
import { emitEvent } from './support/mockRuntime';

// The Plan's right-hand panel: task fields, notes, branch details, force push, resize.

interface BoardFx {
  tasks: { id: string; est: string }[];
  branches: {
    id: string;
    deployments: { env: string; status: string; error: string }[];
  }[];
}

const card = (page: UiPage, id: string) =>
  page.locator(`[data-testid="ade-card"][data-task-id="${id}"] [data-testid="ade-card-head"]`);

async function openTask(page: UiPage, id: string): Promise<void> {
  await card(page, id).click();
  await expect(page.locator(`[data-testid="ade-card"][data-task-id="${id}"]`)).toHaveAttribute(
    'aria-current',
    'true',
  );
  await expect(page.locator('[data-testid="ade-panel"]')).toBeVisible();
}

function updates(control: { log(): { channel: string; args?: unknown }[] }) {
  return control.log().filter((e) => e.channel === IPC.adeTaskUpdateTask);
}

test('clicking a review card opens the task panel', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await page.locator('[data-testid="ade-load-all"]').click();
  const row = page.locator(
    '[data-testid="ade-card"][data-task-id="R_sara"] [data-testid="ade-card-head"]',
  );
  await row.scrollIntoViewIfNeeded();
  await row.click();
  await expect(page.locator('[data-testid="ade-panel-review-note"]')).toBeVisible();
  await row.focus();
  await page.keyboard.press('Enter');
  await expect(page.locator('[data-testid="ade-panel-review-note"]')).toBeVisible();
});

test('Space on a focused card head selects the task', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await card(page, 'T_bill').focus();
  await page.keyboard.press('Space');
  await expect(page.locator('[data-testid="ade-panel"]')).toBeVisible();
  await expect(page.locator('[data-testid="ade-panel-title"]')).toHaveAttribute(
    'placeholder',
    /PAY-102/,
  );
});

test('selecting a task shows its facts and its step', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await openTask(page, 'T_bill');
  await expect(page.locator('[data-testid="ade-panel-title"]')).toHaveAttribute(
    'placeholder',
    /PAY-102/,
  );
  await expect(
    page.locator('[data-testid="ade-main-tab"] [data-testid="ade-main-step"]'),
  ).toBeVisible();
  await expect(page.locator('[data-testid="ade-task-branch"]')).toHaveCount(3);
});

test('Escape in the panel title reverts the text and writes nothing', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch);
  await openTask(page, 'T_notif');
  const name = page.locator('[data-testid="ade-panel-title"]');
  const original = await name.inputValue();
  await name.fill('Discard me');
  await name.press('Escape');
  await expect(name).toHaveValue(original);
  expect(updates(control)).toHaveLength(0);
});

test('name, Issue and PR write UpdateTask patches', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch);
  await openTask(page, 'T_notif');
  const name = page.locator('[data-testid="ade-panel-title"]');
  await name.fill('Notify on mention');
  await name.press('Enter');
  await expect.poll(() => updates(control)).toHaveLength(1);
  expect(updates(control)[0]?.args).toMatchObject({
    taskId: 'T_notif',
    patch: { title: 'Notify on mention', jira: null, hostUrl: null, est: null, kind: null },
  });

  await addLine(page, 'PAY-9');
  await expect.poll(() => calls(control, IPC.adeTaskAddLink)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskAddLink)[0]?.args).toEqual({ taskId: 'T_notif', text: 'PAY-9' });
  await expect(page.locator('[data-testid="ade-task-parked"]')).toHaveCount(0);
});

test('a refused link line shows the backend error and keeps the text', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    {
      channel: IPC.adeTaskAddLink,
      error: { code: 'E_BAD_REQUEST', message: 'Not a link or issue key.' },
    },
  ]);
  await openTask(page, 'T_notif');
  await page.locator('[data-testid="ade-links-add"]').click();
  const paste = page.locator('[data-testid="ade-links-paste"]');
  await paste.fill('not a link');
  await paste.press('Enter');
  await expect(page.locator('[data-testid="ade-links-paste-error"]')).toContainText(
    'Not a link or issue key.',
  );
  await expect(paste).toHaveValue('not a link');
});

test('a refused estimate shows the backend error', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    {
      channel: IPC.adeTaskUpdateTask,
      error: { code: 'invalid', message: 'Enter an estimate like 2h or 3d.' },
    },
  ]);
  await openTask(page, 'T_bill');
  await page.locator('[data-testid="ade-estimate-num"]').fill('1');
  await page.locator('[data-testid="ade-estimate-num"]').press('Tab');
  await expect(page.locator('[data-testid="ade-estimate-error"]')).toContainText(
    'Enter an estimate like 2h or 3d.',
  );
});

test('+ Add repo adds a draft branch in the chosen repo', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch);
  await openTask(page, 'T_bill');
  await page.locator('[data-testid="ade-add-repo"]').click();
  await page.locator('[data-testid="ade-add-repo-option-repo-mobile"]').click();
  await expect
    .poll(() => control.log().filter((e) => e.channel === IPC.adeTaskAddTaskRepo))
    .toHaveLength(1);
  expect(control.log().find((e) => e.channel === IPC.adeTaskAddTaskRepo)?.args).toEqual({
    taskId: 'T_bill',
    codeRepoId: 'repo-mobile',
    base: null,
  });
});

test('+ Add branch attaches an existing branch to this task', async ({ relaunch }) => {
  const added = adeFixture<{ task: unknown }>('add-existing-branch');
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskCandidateBranches, response: adeFixture('candidates') },
    { channel: IPC.adeTaskAddExistingBranch, response: added },
  ]);
  await openTask(page, 'T_bill');
  await page.locator('[data-testid="ade-add-branch"]').click();
  await expect(page.locator('[data-testid="ade-add-attach"]')).toContainText('Adding to');
  await expect(page.locator('[data-testid="ade-add-tab-new"]')).toHaveCount(0);
  await page.locator('[data-testid="ade-branch-search"]').fill('invoice');
  await page.locator('[data-testid^="ade-branch-option-"]').first().click();
  await expect
    .poll(() => control.log().filter((e) => e.channel === IPC.adeTaskAddExistingBranch))
    .toHaveLength(1);
  expect(control.log().find((e) => e.channel === IPC.adeTaskAddExistingBranch)?.args).toEqual({
    codeRepoId: 'repo-web-app',
    name: 'fix/invoice-rounding',
    taskId: 'T_bill',
  });
});

test('Main tab has no notes rows; notes live in the Activity tab', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    {
      channel: IPC.adeTaskHandovers,
      response: {
        handovers: [
          {
            id: 'n1',
            taskId: 'T_bill',
            fromStepId: '',
            fromStepName: '',
            toStepId: '',
            toStepName: '',
            body: '## Q4 pricing launch',
            source: 'user',
            state: 'note',
            finished: false,
            dismissed: false,
            edited: false,
            sessionId: '',
            createdAt: 1,
            updatedAt: 1,
          },
        ],
      },
    },
  ]);
  await openTask(page, 'T_bill');
  const terms = page
    .locator('[data-testid="ade-main-tab"]')
    .getByRole('term', { includeHidden: true });
  const labels = (await terms.allTextContents()).map((s) => s.trim());
  for (const label of ['Issue', 'PR', 'Notes']) expect(labels).not.toContain(label);
  await expect(page.locator('[data-testid="ade-task-notes-row"]')).toHaveCount(0);
  await page.locator('[data-testid="ade-panel-tab-activity"]').click();
  await expect(
    page.locator('[data-testid="ade-activity-tab"] [data-testid="ade-handover-body"]'),
  ).toContainText('Q4 pricing launch');
});

test('a note typed in the composer is sent once, as AddNote', async ({ relaunch }) => {
  const [added] = contract<{ handovers: object[] }>(
    'ade-notes',
    'AdeTaskService.Handovers#chain',
  ).handovers;
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskAddNote, response: added },
  ]);
  await openTask(page, 'T_notif');
  await page.locator('[data-testid="ade-panel-tab-activity"]').click();
  await page.locator('[data-testid="ade-note-add"]').click();
  await page.locator(`[data-testid="ade-note-composer"] ${part('rich-editor')}`).click();
  await page.keyboard.type('check the digest', { delay: 20 });
  await page.locator('[data-testid="ade-note-save"]').click();
  await expect
    .poll(() => control.log().filter((e) => e.channel === IPC.adeTaskAddNote))
    .toHaveLength(1);
  expect(updates(control)).toHaveLength(0);
  const args = control.log().find((e) => e.channel === IPC.adeTaskAddNote)?.args as {
    taskId: string;
    body: string;
  };
  expect(args).toEqual({ taskId: 'T_notif', body: 'check the digest' });
});

test('a branch row tip lists merged and deployed targets with the failed check error', async ({
  relaunch,
}) => {
  const board = adeFixture<BoardFx>('board');
  const auth = board.branches.find((b) => b.id === 'b_auth');
  const preview = auth?.deployments[0];
  if (preview) {
    preview.status = 'unknown';
    preview.error = 'script exited 1';
  }
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: board },
  ]);
  const tip = await openBranchTip(page, 'T_auth', 'b_auth');
  await expect(tip).toContainText('Merged into');
  await expect(tip).toContainText('develop');
  await expect(tip).toContainText('Deployed to');
  await expect(tip).toContainText('script exited 1');
});

test("the panel has no toolbar; actions sit at the tab row's right end", async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await openTask(page, 'T_auth');
  const panel = page.locator('[data-testid="ade-panel"]');
  await expect(panel.locator('[data-slot="panel-header"]')).toHaveCount(0);
  const actions = panel.locator('[data-testid="ade-panel-actions"]');
  await expect(actions.locator('[data-testid="ade-panel-more"]')).toBeVisible();
  const box = await actions.boundingBox();
  const panelBox = await panel.boundingBox();
  const tab = await panel.locator('[data-testid="ade-panel-tab-main"]').boundingBox();
  if (!box || !panelBox || !tab) {
    throw new Error('missing bounding box');
  }
  expect(panelBox.x + panelBox.width - (box.x + box.width)).toBeLessThanOrEqual(8);
  expect(box.y + box.height).toBeGreaterThan(tab.y);
  expect(box.y).toBeLessThan(tab.y + tab.height);
  await page.locator('[data-testid="ade-branch-row"][data-branch-id="b_cart"]').first().click();
  await expect(page.locator('[data-testid="ade-main-tab"]')).toBeVisible();
  await expect(panel.locator('[data-slot="panel-header"]')).toHaveCount(0);
});

test('a branch row on the Plan opens its task on the Main tab, no branch view', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch);
  await page.locator('[data-testid="ade-branch-row"][data-branch-id="b_cart"]').first().click();
  await expect(page.locator('[data-testid="ade-main-tab"]')).toBeVisible();
  await expect(
    page.locator('[data-testid="ade-task-branch"][data-branch-id="b_cart"]'),
  ).toBeVisible();
  await expect(page.locator('[data-testid="ade-panel-back"]')).toHaveCount(0);
  await expect(page.locator('[data-testid="ade-card"][aria-current="true"]')).toHaveAttribute(
    'data-task-id',
    'T_cart',
  );
});

test('Force push on the branch row asks first and sends the branch', async ({ relaunch }) => {
  const board = adeFixture<{ plan: { unpushed: Record<string, boolean> } }>('board');
  board.plan.unpushed = { b_deps: true };
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: board },
    { channel: IPC.adeTaskForcePush, response: adeFixture('force-push') },
  ]);
  const branch = await openBranchRow(page, 'T_deps', 'b_deps');
  await branch.locator('[data-testid="ade-force-push"]').click();
  await page.locator('[data-testid="ade-confirm-yes"]').click();
  await expect
    .poll(() => control.log().filter((e) => e.channel === IPC.adeTaskForcePush))
    .toHaveLength(1);
  expect(control.log().find((e) => e.channel === IPC.adeTaskForcePush)?.args).toEqual({
    branchId: 'b_deps',
  });
});

test('a pushed branch offers no Force push', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  const branch = await openBranchRow(page, 'T_deps', 'b_deps');
  await expect(branch).toBeVisible();
  await expect(branch.locator('[data-testid="ade-force-push"]')).toHaveCount(0);
});

test('dragging the handle persists the dragged width; a click persists nothing', async ({
  relaunch,
}) => {
  const { window: page, control } = await openPlan(relaunch);
  await openTask(page, 'T_bill');
  const handle = page.locator('[data-testid="ade-panel-resize-handle"]');
  const startWidth = Number(await handle.getAttribute('aria-valuenow'));
  const box = await handle.boundingBox();
  if (!box) throw new Error('no handle');
  const x = box.x + box.width / 2;
  const y = box.y + 200;
  const widthWrites = () =>
    control
      .log()
      .filter((e) => e.channel === IPC.layoutSet && JSON.stringify(e.args).includes('"ade"'));
  await page.mouse.click(x, y);
  expect(widthWrites()).toHaveLength(0);
  await page.mouse.move(x, y);
  await page.mouse.down();
  // Right: the panel narrows, the list widens; left clamps at the 360px list floor.
  await page.mouse.move(x + 120, y, { steps: 6 });
  await page.mouse.up();
  await expect.poll(() => widthWrites()).toHaveLength(1);
  expect(widthWrites()[0]?.args).toEqual({
    patch: { panel: { ade: { width: startWidth - 120 } } },
  });
});

test('arrow keys on the handle resize and persist the panel width', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch);
  await openTask(page, 'T_bill');
  const handle = page.locator('[data-testid="ade-panel-resize-handle"]');
  const startWidth = Number(await handle.getAttribute('aria-valuenow'));
  await handle.focus();
  await page.keyboard.press('ArrowLeft');
  const writes = () =>
    control
      .log()
      .filter((e) => e.channel === IPC.layoutSet && JSON.stringify(e.args).includes('"ade"'));
  await expect.poll(() => writes().length).toBe(1);
  const patch = writes()[0]?.args as { patch: { panel: { ade: { width: number } } } };
  expect(patch.patch.panel.ade.width).toBeGreaterThan(startWidth);
});

test('the Advanced switch saves ade.headlessSettingSources with the dialog', async ({
  relaunch,
}) => {
  const { window: page, control } = await openPlan(relaunch);
  await emitEvent(page, IPC.openSettings, undefined);
  await page.locator('[data-testid="settings-section-Advanced"]').click();
  const sw = page.locator('[data-testid="settings-ade-headless-sources"]');
  await expect(sw).toHaveAttribute('aria-checked', 'false');
  await sw.click();
  expect(
    control
      .log()
      .some(
        (e) =>
          e.channel === IPC.settingsSet &&
          JSON.stringify(e.args).includes('headlessSettingSources'),
      ),
  ).toBe(false);
  await page.locator('[data-testid="settings-save"]').click();
  await expect
    .poll(() =>
      control
        .log()
        .some(
          (e) =>
            e.channel === IPC.settingsSet &&
            JSON.stringify(e.args).includes('"headlessSettingSources":"user"'),
        ),
    )
    .toBe(true);
});

test('contract: a deployed environment and one whose script failed show as the backend reports them', async ({
  relaunch,
}) => {
  const facts = contract<{ env: string; status: string; error: string }[]>(
    'repo-env',
    'AdeTaskService.Branch#deployments',
  );
  const board = adeFixture<BoardFx>('board');
  const target = board.branches.find((b) => b.id === 'b_bill');
  if (target)
    target.deployments = facts.map((d) => ({
      ...d,
      deployedSha: d.status === 'deployed' ? 'abc1234' : '',
    }));
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: board },
  ]);
  const tip = await openBranchTip(page, 'T_bill', 'b_bill');
  const broken = facts.find((d) => d.error);
  await expect(tip).toContainText('abc1234');
  await expect(tip).toContainText(broken?.error ?? '');
});

test('a running setup shows a ticking preparing tag', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  const tag = page
    .locator('[data-testid="ade-task"][data-task-id="T_push"] [data-testid="ade-tag"]')
    .and(page.locator('[aria-label*="preparing" i]'));
  await expect(tag).toHaveCount(1);
  const first = await tag.getAttribute('aria-label');
  await expect.poll(async () => tag.getAttribute('aria-label')).not.toBe(first);
});

test('a failed setup shows its log in the task, Retry setup sends the branch', async ({
  relaunch,
}) => {
  const { window: page, control } = await openPlan(relaunch);
  await openTask(page, 'T_search');
  const setup = page.locator('[data-testid="ade-worktree-setup"]');
  await expect(setup).toBeVisible();
  await expect(setup).toContainText('failed');
  await expect(setup.locator('[data-testid="script-progress-reason"]')).toHaveText(
    'exited with status 1',
  );
  await expect(setup.locator('[data-testid="ade-run-log"]')).toContainText('ERR_PNPM_FETCH_404');

  await page.locator('[data-testid="ade-setup-retry"]').click();
  await expect
    .poll(() => control.log().filter((e) => e.channel === IPC.adeTaskRetrySetup))
    .toHaveLength(1);
  expect(control.log().find((e) => e.channel === IPC.adeTaskRetrySetup)?.args).toEqual({
    branchId: 'b_searchui',
  });
});

test('a ready setup shows no setup block', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  const branch = await openBranchRow(page, 'T_search', 'b_search');
  await expect(branch).toBeVisible();
  await expect(
    page
      .locator('[data-testid="ade-task-branch-item"][data-branch-id="b_search"]')
      .locator('[data-testid="ade-worktree-setup"]'),
  ).toHaveCount(0);
});

test('agent-made branches carry a sparkle', async ({ relaunch }) => {
  const board = adeBoard((b) => {
    const task = b.tasks.find((x) => x.id === 'T_bill');
    const branch = b.branches.find((x) => x.taskId === task?.id && x.name !== '');
    if (branch) branch.origin = 'agent';
  });
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: board },
  ]);
  await openTask(page, 'T_bill');
  const sparkle = page.locator('[data-testid="ade-task-branch"] [data-testid="ade-branch-agent"]');
  await expect(sparkle).toHaveCount(1);
  await sparkle.hover();
  await expect(
    page.locator('[data-testid="ade-branch-tip"]').getByText('Added or named by an agent').first(),
  ).toBeVisible();
});

test('a change request link opens in the browser', async ({ relaunch }) => {
  const url = 'https://github.com/acme/web-app/pull/7';
  const board = adeBoard((b) => {
    const task = b.tasks.find((x) => x.id === 'T_bill');
    Object.assign(task ?? {}, {
      hostUrl: url,
      hostLink: { provider: 'github', kind: 'changeRequest', ref: 'acme/web-app#7' },
    });
  });
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: board },
    { channel: IPC.linkOpenExternal, response: null },
  ]);
  await openTask(page, 'T_bill');
  // The branches push the link strip below the fold: wheel the tab to it.
  await page.locator('[data-testid="ade-main-tab"]').hover();
  await page.mouse.wheel(0, 600);
  const card = await openCard(page, 'acme/web-app#7');
  await card.locator('[data-testid="ade-links-card-title"]').click();
  await expect
    .poll(() => control.log().filter((e) => e.channel === IPC.linkOpenExternal))
    .toHaveLength(1);
  expect(control.log().find((e) => e.channel === IPC.linkOpenExternal)?.args).toEqual({ url });
});

test('a menu opened by keyboard hangs from its button, not the pointer', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await openTask(page, 'T_auth');
  const more = page.locator('[data-testid="ade-panel-more"]');
  await page.mouse.move(2, 2);
  await more.press('Enter');
  const item = page.locator('[data-testid^="menu-item-"]').first();
  await expect(item).toBeVisible();
  const button = await more.boundingBox();
  const entry = await item.boundingBox();
  if (!button || !entry) {
    throw new Error('missing bounding box');
  }
  expect(entry.y).toBeGreaterThanOrEqual(button.y);
  expect(Math.abs(entry.y - button.y)).toBeLessThan(80);
  expect(Math.abs(entry.x - button.x)).toBeLessThan(320);
});
