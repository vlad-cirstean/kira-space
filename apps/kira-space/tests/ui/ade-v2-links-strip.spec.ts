import type { Page } from '@playwright/test';
import type { ContractJson } from '@workbench/testing/ui/contract';
import { emitPrompts, routed } from '@workbench/testing/ui/prompts';
import { expect, test } from './fixtures';
import {
  type AdeBoardFx,
  adeBoard,
  adeFixture,
  FIXED_NOW,
  openDetails,
  openPlan,
  openTask,
} from './support/adeV2';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';
import { addLine, faced, openCard, openIn, row, section } from './support/links';
import type { ControlSnapshot } from './support/types';

// The link strip: category sections flowing through columns of rows, the click-open card, keyboard, loading, and the same strip
// in the handoff dialogs and the Run dialog. UI half of contracts ade-details-links and ade-handover;
// backend halves: flows/adeflow TestDetailsLinks and TestStageHandover.

const t = (id: string) => `[data-testid="${id}"]`;

interface ArtifactFx {
  id: string;
  kind: string;
  title: string;
  ref: string;
  url: string;
  status: string;
  repo: string;
  source: string;
  sessionId: string;
  createdAt: number;
}

// Eight links: the Jira slot PAY-130, PAY-12, api!9, feat/x, api!7 (detected), Design spec, Runbook, wiki.example/x.
const listed = (): ArtifactFx[] =>
  contract<{ artifacts: ArtifactFx[] }>(
    'ade-details-links',
    'AdeTaskService.Artifacts',
  ).artifacts.map((a, i) => ({ ...a, id: a.source === 'user' ? `a_${i}` : '' }));

const DETECTED_BRANCH: ArtifactFx = {
  id: '',
  kind: 'branch',
  title: 'feat/api-work',
  ref: 'feat/api-work',
  url: 'https://forge.test/acme/api/-/tree/feat/api-work',
  status: 'pushed',
  repo: 'api',
  source: 'git',
  sessionId: '',
  createdAt: 0,
};

const DEPLOYMENT: ArtifactFx = {
  ...DETECTED_BRANCH,
  kind: 'deployment',
  title: 'staging',
  ref: 'abc1234',
  url: '',
  status: 'deployed',
};

const DETECTED_CR: ArtifactFx = {
  ...DETECTED_BRANCH,
  kind: 'changeRequest',
  title: 'api!7',
  ref: 'api!7',
  url: 'https://forge.test/acme/api/-/merge_requests/7',
  status: 'open',
};

const base = (artifacts: ArtifactFx[] = [...listed(), DETECTED_CR]): ControlSnapshot[] => [
  { channel: IPC.adeTaskArtifacts, response: { artifacts: artifacts.map(faced), gaps: [] } },
  {
    channel: IPC.adeTaskAddLink,
    response: contract('ade-details-links', 'AdeTaskService.AddLink'),
  },
  { channel: IPC.adeTaskRemoveArtifact, response: null },
  { channel: IPC.linkOpenExternal, response: null },
];

const OWN_PR_URL = 'https://github.com/acme/api/pull/77';
const OWN_PR: ArtifactFx = {
  ...DETECTED_BRANCH,
  id: 'a_own',
  kind: 'changeRequest',
  title: 'Own PR',
  ref: '#77',
  url: OWN_PR_URL,
  status: '',
  source: 'agent',
  createdAt: 5,
};

// The board reports PR 77 for the task's branch, so the stored agent row is the task's own PR.
function ownPrControl(): ControlSnapshot[] {
  const response = adeFixture<{ branches: Record<string, unknown> }>('change-requests');
  response.branches.d_alerts_api = {
    ...(response.branches.b_cart as object),
    number: 77,
    title: 'Own PR',
    state: 'Open',
    url: OWN_PR_URL,
  };
  return [{ channel: IPC.adeTaskChangeRequests, response }, ...base([...listed(), OWN_PR])];
}

const focusedTestid = (page: Page) =>
  page.evaluate(() => document.activeElement?.getAttribute('data-testid') ?? '');

test('eight links stack in category sections; only the task own links sit in a card', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, base());
  await openDetails(page);
  const strip = page.locator(t('ade-links'));
  await expect(
    strip.locator(t('ade-links-section')).evaluateAll((els) => els.map((e) => e.dataset.category)),
  ).resolves.toEqual(['changeRequest', 'issue', 'branch', 'docs', 'other']);
  await expect(strip.locator(t('ade-links-row'))).toHaveCount(8);
  // Main: the Jira slot and the detected api!7. Everything else is a related row on open ground.
  await expect(strip.locator(`${t('ade-links-row')}[data-tier="main"]`)).toHaveCount(2);
  await expect(strip.locator(t('ade-links-main'))).toHaveCount(2);
  await expect(section(page, 'changeRequest').locator(t('ade-links-main'))).toHaveCount(1);
  await expect(section(page, 'issue').locator(t('ade-links-main'))).toHaveCount(1);
  await expect(section(page, 'docs').locator(t('ade-links-main'))).toHaveCount(0);
  await expect(section(page, 'docs').locator(t('ade-links-related'))).toHaveCount(1);
  const panel = await page.locator(t('ade-details-tab')).boundingBox();
  expect(panel?.width ?? 0).toBeGreaterThanOrEqual(340);
});

test('nine docs all show: no fold, no card', async ({ relaunch }) => {
  const docs: ArtifactFx[] = Array.from({ length: 9 }, (_, i) => ({
    ...DETECTED_BRANCH,
    id: `d_${i}`,
    kind: 'doc',
    title: `Doc ${i + 1}`,
    ref: '',
    url: `https://wiki.example/doc-${i + 1}`,
    status: '',
    repo: '',
    source: 'user',
  }));
  const { window: page } = await openPlan(relaunch, base(docs));
  await openDetails(page);
  const docsSection = section(page, 'docs');
  await expect(docsSection.locator(t('ade-links-row'))).toHaveCount(9);
  await expect(docsSection.locator(t('ade-links-main'))).toHaveCount(0);
  await expect(page.locator(t('ade-links-more'))).toHaveCount(0);
});

test('rows are one tab stop; arrows, Home and End move focus through the sections', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, base());
  await openDetails(page);
  // DOM order: api!7 (main) then api!9, PAY-130 (main) then PAY-12, feat/x, Design spec, Runbook, x.
  await page.locator(t('ade-links-add')).focus();
  await page.keyboard.press('Tab');
  await expect(row(page, 'api!7')).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(page.locator(`${t('ade-links-row')}:focus`)).toHaveCount(0);
  await row(page, 'api!7').focus();
  await page.keyboard.press('ArrowDown');
  await expect(row(page, 'api!9')).toBeFocused();
  await page.keyboard.press('ArrowRight');
  await expect(row(section(page, 'issue'), 'PAY-130')).toBeFocused();
  await page.keyboard.press('End');
  await expect(row(page, 'https://wiki.example/x')).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await expect(row(page, 'api!7')).toBeFocused();
  await page.keyboard.press('Home');
  await expect(row(page, 'api!7')).toBeFocused();
  await page.keyboard.press('ArrowUp');
  await expect(row(page, 'https://wiki.example/x')).toBeFocused();
  await page.keyboard.press('ArrowUp');
  await expect(row(section(page, 'docs'), 'Runbook')).toBeFocused();
});

test('contract: opening a pasted link sends the URL the backend opens', async ({ relaunch }) => {
  const args = contract<{ url: string }>('link-open', 'args:LinkService.OpenExternal');
  const image: ArtifactFx = {
    ...DETECTED_BRANCH,
    id: 'a_img',
    kind: 'doc',
    title: 'Base image',
    ref: '',
    url: args.url,
    status: '',
    repo: '',
    source: 'user',
  };
  const { window: page, control } = await openPlan(relaunch, base([image]));
  await openDetails(page);
  await row(page, 'Base image').focus();
  await page.keyboard.press('Enter');
  await expect.poll(() => calls(control, IPC.linkOpenExternal)).toHaveLength(1);
  expect(calls(control, IPC.linkOpenExternal)[0]?.args).toEqual(args);
});

test('Enter opens in the browser; Space opens the card, Esc closes it', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, base());
  await openDetails(page);
  const runbook = listed().find((a) => a.title === 'Runbook');
  const mr = listed().find((a) => a.title === 'api!9');
  await row(page, 'Runbook').focus();
  await page.keyboard.press('Enter');
  await expect.poll(() => calls(control, IPC.linkOpenExternal)).toHaveLength(1);
  expect(calls(control, IPC.linkOpenExternal)[0]?.args).toEqual({ url: runbook?.url });

  await row(page, 'api!9').focus();
  await page.keyboard.press('Enter');
  await expect.poll(() => calls(control, IPC.linkOpenExternal)).toHaveLength(2);
  expect(calls(control, IPC.linkOpenExternal)[1]?.args).toEqual({ url: mr?.url });

  await row(page, 'Runbook').focus();
  await page.keyboard.press(' ');
  const card = page.locator(t('ade-links-card'));
  await expect(card).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(card).toHaveCount(0);
  await expect(row(page, 'Runbook')).toBeFocused();
  await page.keyboard.press('Alt+ArrowDown');
  await expect(card).toBeVisible();
  await page.keyboard.press('Escape');
  // A stray click from Space would add calls.
  expect(calls(control, IPC.linkOpenExternal)).toHaveLength(2);
});

test('a click opens the link in the browser, per kind; a link with no url shows its card', async ({
  relaunch,
}) => {
  const { window: page, control } = await openPlan(relaunch, base());
  await openDetails(page);
  const urlOf = (title: string) => listed().find((a) => a.title === title)?.url ?? '';
  const table: { text: string; url: string }[] = [
    { text: 'PAY-130', url: 'https://acme.atlassian.net/browse/PAY-130' },
    { text: 'PAY-12', url: urlOf('PAY-12') },
    { text: 'api!9', url: urlOf('api!9') },
    { text: 'feat/x', url: urlOf('feat/x') },
    { text: 'Design spec', url: urlOf('Design spec') },
    { text: urlOf('wiki.example/x'), url: urlOf('wiki.example/x') },
  ];
  for (const row of table) {
    const opened = calls(control, IPC.linkOpenExternal).length;
    await openIn(page, row.text);
    await expect.poll(() => calls(control, IPC.linkOpenExternal).length).toBe(opened + 1);
    expect(calls(control, IPC.linkOpenExternal).at(-1)?.args).toEqual({ url: row.url });
    await expect(page.locator(t('ade-links-card'))).toHaveCount(0);
  }
});

test('a link with nothing to open shows its card', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, base([...listed(), DEPLOYMENT]));
  await openDetails(page);
  await openIn(page, 'staging');
  await expect(page.locator(t('ade-links-card'))).toBeVisible();
  expect(calls(control, IPC.linkOpenExternal)).toHaveLength(0);
});

test('right-click opens the card and opens nothing', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, base());
  await openDetails(page);
  await openCard(page, 'Runbook');
  expect(calls(control, IPC.linkOpenExternal)).toHaveLength(0);
  await expect(row(page, 'Runbook')).toHaveAttribute('aria-expanded', 'true');
  await page.keyboard.press('Escape');
  await expect(page.locator(t('ade-links-card'))).toHaveCount(0);
});

test('every row points at the hint', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, base());
  await openDetails(page);
  const hint = page.locator(t('ade-links-hint'));
  await expect(hint).toContainText('opens the link in the browser');
  const id = await hint.getAttribute('id');
  const rows = page.locator(t('ade-links-row'));
  const n = await rows.count();
  for (let i = 0; i < n; i++)
    await expect(rows.nth(i)).toHaveAttribute('aria-describedby', id ?? '');
});

test('F2 opens the editor, Esc cancels it; Delete removes a stored link, not a detected one', async ({
  relaunch,
}) => {
  const { window: page, control } = await openPlan(relaunch, base());
  await openDetails(page);
  await row(page, 'Runbook').focus();
  await page.keyboard.press('F2');
  const input = page.locator(t('ade-links-edit-input'));
  await expect(input).toBeVisible();
  await input.fill('discarded');
  await input.press('Escape');
  await expect(input).toHaveCount(0);
  await expect(page.locator(t('ade-links-card'))).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.locator(t('ade-links-card'))).toHaveCount(0);
  expect(calls(control, IPC.adeTaskEditLink)).toHaveLength(0);

  await row(page, 'api!7').focus();
  await page.keyboard.press('Delete');
  await row(page, 'Runbook').focus();
  await page.keyboard.press('Delete');
  await expect.poll(() => calls(control, IPC.adeTaskRemoveArtifact)).toHaveLength(1);
  const runbook = listed().find((a) => a.title === 'Runbook');
  expect(calls(control, IPC.adeTaskRemoveArtifact)[0]?.args).toEqual({
    taskId: 'T_alerts',
    id: runbook?.id,
  });
});

test('+ on a focused row opens the add popover', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, base());
  await openDetails(page);
  await row(page, 'Runbook').focus();
  await page.keyboard.press('+');
  await expect(page.locator(t('ade-links-add-popover'))).toBeVisible();
  await expect(page.locator(t('ade-links-paste'))).toBeFocused();
});

test('slot rows show while artifacts load, then the rest join', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, [
    {
      channel: IPC.adeTaskArtifacts,
      response: { artifacts: [...listed(), DETECTED_CR].map(faced), gaps: [] },
      hold: true,
    },
  ]);
  await openDetails(page);
  await expect(page.locator(t('ade-links-skeleton'))).toHaveCount(1);
  // The Jira and host slots come from the task, not from Artifacts.
  const slots = page.locator(
    `${t('ade-links-row')}[data-origin="jira"], ${t('ade-links-row')}[data-origin="host"]`,
  );
  await expect(slots.first()).toBeVisible();
  await expect
    .poll(async () => [await slots.count(), await page.locator(t('ade-links-row')).count()])
    .toEqual([expect.any(Number), expect.any(Number)]);
  expect(await page.locator(t('ade-links-row')).count()).toBe(await slots.count());
  control.release(IPC.adeTaskArtifacts);
  await expect(page.locator(t('ade-links-row'))).toHaveCount(8);
  await expect(page.locator(t('ade-links-skeleton'))).toHaveCount(0);
});

test('own Jira and PR links lead their sections', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, ownPrControl());
  await openDetails(page);
  await expect(row(section(page, 'changeRequest'), 'Own PR')).toBeVisible();
  const texts = (category: string) =>
    section(page, category).locator(t('ade-links-row')).allTextContents();
  const [first, second] = await texts('changeRequest');
  expect(first).toContain('Own PR');
  expect(second).toContain('api!9');
  const issues = await texts('issue');
  expect(issues.map((x) => x.match(/PAY-\d+/)?.[0])).toEqual(['PAY-130', 'PAY-12']);
});

// Handoff dialogs: the strip in add mode, on every move and the pass.

const dialogLinks = (page: Page) =>
  page.locator(t('ade-stage-dialog')).locator(t('ade-stage-links'));

async function noEditInCard(page: Page, text: string): Promise<void> {
  await openCard(page, text);
  await expect(page.locator(t('ade-links-card'))).toBeVisible();
  await expect(page.locator(t('ade-links-card-remove'))).toHaveCount(0);
  await expect(page.locator(t('ade-links-card-edit'))).toHaveCount(0);
  await page.keyboard.press('Escape');
}

test('a stage move shows the strip in add mode; + adds a link; cards have no edit or remove', async ({
  relaunch,
}) => {
  const { window: page, control } = await openPlan(
    relaunch,
    base([...listed(), DETECTED_CR, DETECTED_BRANCH]),
  );
  await openTask(page, 'T_auth');
  await page.locator(t('ade-step-back')).click();
  const links = dialogLinks(page);
  await expect(links.locator(t('ade-links'))).toHaveAttribute('data-mode', 'add');
  await expect(row(links, 'Runbook')).toBeVisible();
  await expect(
    links.locator(`${t('ade-links-row')}[data-origin="detected"][data-kind="branch"]`),
  ).toHaveCount(1);
  await noEditInCard(page, 'Runbook');
  await openIn(page, 'Runbook');
  await expect.poll(() => calls(control, IPC.linkOpenExternal)).toHaveLength(1);
  await expect(page.locator(t('ade-stage-dialog'))).toBeVisible();

  await addLine(page, 'https://wiki.example/handoff');
  await expect.poll(() => calls(control, IPC.adeTaskAddLink)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskAddLink)[0]?.args).toEqual({
    taskId: 'T_auth',
    text: 'https://wiki.example/handoff',
  });
});

test('detected branches show on every move', async ({ relaunch }) => {
  const { window: page } = await openPlan(
    relaunch,
    base([...listed(), DETECTED_CR, DETECTED_BRANCH]),
  );
  await openTask(page, 'T_alerts');
  await page.locator(t('ade-step-pick')).click();
  await page.locator(t('ade-step-option-done')).click();
  const dialog = page.locator(t('ade-stage-dialog'));
  const branch = dialogLinks(page).locator(
    `${t('ade-links-row')}[data-origin="detected"][data-kind="branch"]`,
  );
  await expect(branch).toHaveCount(1);
  const other = await dialog
    .locator(`${t('ade-stage-target')} option`)
    .evaluateAll((els) => els.map((e) => (e as HTMLOptionElement).value).find((v) => v !== 'done'));
  await dialog.locator(t('ade-stage-target')).selectOption(other ?? '');
  await expect(branch).toHaveCount(1);
});

type Json = ContractJson;
interface BoardFx {
  tasks: Json[];
  statuses: Json[];
  repos: Json[];
  [key: string]: unknown;
}

const ORCH = 'T_orch';
const CHILD = 'T_child';

function orchestratorBoard() {
  const fx = contract<BoardFx>('ade-orchestrator', 'AdeTaskService.Board#orchestrator');
  const base = adeFixture<BoardFx>('board');
  return adeBoard((board) => {
    const [orch, child] = fx.tasks as [Json, Json];
    orch.id = ORCH;
    orch.workflowId = 'orch';
    orch.workflow = { ...orch.workflow, id: 'orch' };
    orch.workflow.steps[0].id = 'plan';
    for (const r of orch.runs) Object.assign(r, { id: 'run_orch', taskId: ORCH, stepId: 'plan' });
    child.id = CHILD;
    child.parentId = ORCH;
    child.handoverIn = { ...child.handoverIn, taskId: CHILD, fromTaskId: ORCH };
    for (const task of [orch, child]) {
      task.createdAt = FIXED_NOW - 864e5;
      task.branchIds = [];
    }
    orch.entryStepId = 'done';
    orch.statusId = 'done';
    orch.runs = [];
    board.tasks = [orch, child] as typeof board.tasks;
    board.statuses = base.statuses;
    board.repos = base.repos;
    board.branches = [];
    board.history = [];
    board.plan = {
      backlog: [],
      day: { [ORCH]: '2026-09-22', [CHILD]: '2026-09-22' },
      order: [ORCH, CHILD],
      queuedAfter: {},
      unpushed: {},
    };
  });
}

test('the orchestrator pass dialog shows the strip', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: orchestratorBoard() },
    ...base(),
  ]);
  const orch = page.locator(`${t('ade-card')}[data-task-id="${ORCH}"]`);
  await orch.locator(t('ade-task-action-nextPass')).click();
  const links = dialogLinks(page);
  await expect(links.locator(t('ade-links'))).toHaveAttribute('data-mode', 'add');
  await expect(page.locator(t('ade-stage-pass-target'))).toBeVisible();
  await expect(row(links, 'Runbook')).toBeVisible();
});

// The routed handover prompt: same dialog, same strip.

interface HandoverFx {
  [key: string]: unknown;
}

test('the routed handover prompt shows the strip', async ({ relaunch }) => {
  const board = contract<{ tasks: { handoverDrafts: HandoverFx[] }[] }>(
    'ade-handover',
    'AdeTaskService.Board#draft',
  );
  const draft = board.tasks[0]?.handoverDrafts[0];
  const withDraft = (b: AdeBoardFx): void => {
    const alerts = b.tasks.find((x) => x.id === 'T_alerts');
    if (!alerts) throw new Error('T_alerts missing');
    alerts.handoverDrafts = [
      {
        ...draft,
        id: 'h_draft',
        taskId: 'T_alerts',
        fromStepId: 'spec',
        fromStepName: 'Spec',
        updatedAt: 1,
      },
    ] as typeof alerts.handoverDrafts;
  };
  const entry = routed('handover', 'T_alerts');
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: adeBoard(withDraft) },
    { channel: IPC.promptsList, response: [entry] },
    ...base(),
  ]);
  await emitPrompts(page, [entry]);
  await expect(page.locator(t('ade-stage-dialog'))).toBeVisible();
  const links = dialogLinks(page);
  await expect(links.locator(t('ade-links'))).toHaveAttribute('data-mode', 'add');
  await expect(row(links, 'Runbook')).toBeVisible();
});

test('the Run dialog shows a read-only strip and keeps its own focus', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, [
    {
      channel: IPC.adeTaskBoard,
      response: adeBoard((b) => {
        const alerts = b.tasks.find((x) => x.id === 'T_alerts');
        if (!alerts) throw new Error('T_alerts missing');
        alerts.entryStepId = 'plan';
        alerts.workflowId = 'standard';
        alerts.runs = [];
      }),
    },
    ...base(),
  ]);
  await page
    .locator(`${t('ade-task')}[data-task-id="T_alerts"] ${t('ade-task-action-run')}`)
    .click();
  const dialog = page.locator(t('ade-run-dialog'));
  const links = dialog.locator(t('ade-run-links'));
  await expect(links.locator(t('ade-links'))).toHaveAttribute('data-mode', 'view');
  await expect(row(links, 'Runbook')).toBeVisible();
  await expect(links.locator(t('ade-links-add'))).toHaveCount(0);
  await expect.poll(() => focusedTestid(page)).toMatch(/^ade-run-(message|branch)$/);
  await openIn(links, 'api!9');
  await expect.poll(() => calls(control, IPC.linkOpenExternal)).toHaveLength(1);
  await openIn(links, 'Runbook');
  await expect.poll(() => calls(control, IPC.linkOpenExternal)).toHaveLength(2);
  await expect(dialog).toBeVisible();
  await openCard(links, 'Runbook');
  await expect(page.locator(t('ade-links-card-remove'))).toHaveCount(0);
  await expect(page.locator(t('ade-links-card-edit'))).toHaveCount(0);
  await expect(page.locator(t('ade-origin-session'))).toHaveCount(0);
});

test('the Run dialog lists the own PR first', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    {
      channel: IPC.adeTaskBoard,
      response: adeBoard((b) => {
        const alerts = b.tasks.find((x) => x.id === 'T_alerts');
        if (!alerts) throw new Error('T_alerts missing');
        alerts.entryStepId = 'plan';
        alerts.workflowId = 'standard';
        alerts.runs = [];
      }),
    },
    ...ownPrControl(),
  ]);
  await page
    .locator(`${t('ade-task')}[data-task-id="T_alerts"] ${t('ade-task-action-run')}`)
    .click();
  const links = page.locator(t('ade-run-dialog')).locator(t('ade-run-links'));
  const cr = section(links, 'changeRequest').locator(t('ade-links-row'));
  await expect(cr).toHaveCount(2);
  expect((await cr.allTextContents())[0]).toContain('Own PR');
});
