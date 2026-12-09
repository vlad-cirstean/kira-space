import type { Page } from '@playwright/test';
import { emitPrompts, routed } from '@workbench/testing/ui/prompts';
import { expect, test } from './fixtures';
import { type AdeBoardFx, adeBoard, openPlan, openTask } from './support/adeV2';
import { contract } from './support/contract';
import { armFirstFrame, firstFrame, framesLate } from './support/firstFrame';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';
import { stubClipboard } from './support/logSpecs';
import { emitWailsEvent } from './support/mockRuntime';
import { dragAcross } from './support/selection';
import type { ControlSnapshot } from './support/types';

// Stage handover: the routed prompt, stage dialog, notes chain and Run dialog block. Backend half:
// adeflow TestStageHandover.

const t = (id: string) => `[data-testid="${id}"]`;

interface HandoverFx {
  id: string;
  targetBranchId?: string;
  targetLabel?: string;
  taskId: string;
  fromStepId: string;
  fromStepName: string;
  toStepId: string;
  toStepName: string;
  body: string;
  source: string;
  state: string;
  finished: boolean;
  dismissed: boolean;
  edited: boolean;
  createdAt: number;
  updatedAt: number;
}

const BODY = 'Form wired; validation missing.';

function recorded(): { draft: HandoverFx; handed: HandoverFx[] } {
  const board = contract<{ tasks: { handoverDrafts: HandoverFx[] }[] }>(
    'ade-handover',
    'AdeTaskService.Board#draft',
  );
  const draft = board.tasks[0]?.handoverDrafts[0];
  if (!draft) throw new Error('contract board has no draft');
  const history = contract<{ handovers: HandoverFx[] }>('ade-handover', 'AdeTaskService.Handovers');
  return { draft, handed: history.handovers };
}

function alertsOf(b: AdeBoardFx): AdeBoardFx['tasks'][number] {
  const alerts = b.tasks.find((x) => x.id === 'T_alerts');
  if (!alerts) throw new Error('T_alerts missing');
  return alerts;
}

function sessionDraft(): HandoverFx {
  return {
    ...recorded().draft,
    id: 'h_draft',
    taskId: 'T_alerts',
    fromStepId: 'spec',
    fromStepName: 'Spec',
  };
}

const stageNotes = (page: Page) => page.locator(t('ade-stage-notes')).locator('.ProseMirror');

async function stepDoneArgs(control: Parameters<typeof calls>[0]): Promise<unknown> {
  await expect.poll(() => calls(control, IPC.adeTaskStepDone)).toHaveLength(1);
  return calls(control, IPC.adeTaskStepDone)[0]?.args;
}

/** Each-repo drafts on T_alerts, board and handovers read both. */
function eachRepoSnapshots(drafts: HandoverFx[]): ControlSnapshot[] {
  return [
    {
      channel: IPC.adeTaskBoard,
      response: adeBoard((b) => {
        alertsOf(b).handoverDrafts = drafts;
      }),
    },
    { channel: IPC.adeTaskHandovers, response: { handovers: drafts } },
  ];
}

/** T_alerts waiting on its Run dialog with the recorded handover as input. */
function runHandoverSnapshots(extra: (a: ReturnType<typeof alertsOf>) => void = () => {}) {
  const { handed } = recorded();
  return snapshots((b) => {
    const alerts = alertsOf(b);
    alerts.entryStepId = 'plan';
    alerts.workflowId = 'standard';
    alerts.runs = [];
    extra(alerts);
    alerts.handoverIn = { ...(handed[0] as HandoverFx), toStepId: 'plan', fromStepName: 'Spec' };
  });
}

async function openRunDialog(page: Page): Promise<void> {
  await page
    .locator(`${t('ade-task')}[data-task-id="T_alerts"] ${t('ade-task-action-run')}`)
    .click();
}

/** T_alerts sits on its manual Spec step, with the session's finished draft. */
function withDraft(b: AdeBoardFx): void {
  alertsOf(b).handoverDrafts = [{ ...sessionDraft(), updatedAt: 1 }];
}

function snapshots(edit: (b: AdeBoardFx) => void): ControlSnapshot[] {
  const { handed } = recorded();
  return [
    { channel: IPC.adeTaskBoard, response: adeBoard(edit) },
    {
      channel: IPC.adeTaskHandovers,
      response: {
        handovers: [
          sessionDraft(),
          ...handed.map((h, i) => ({ ...h, id: `h_${i}`, taskId: 'T_alerts' })),
        ],
      },
    },
  ];
}

async function openRouted(
  relaunch: Parameters<typeof openPlan>[0],
): Promise<{ page: Page; control: Awaited<ReturnType<typeof openPlan>>['control'] }> {
  const entry = routed('handover', 'T_alerts');
  const { window: page, control } = await openPlan(relaunch, [
    ...snapshots(withDraft),
    { channel: IPC.promptsList, response: [entry] },
  ]);
  await emitPrompts(page, [entry]);
  await expect(page.locator(t('ade-stage-dialog'))).toBeVisible();
  return { page, control };
}

test('contract: the routed handover prompt shows the draft and Move sends StepDone with edited notes', async ({
  relaunch,
}) => {
  const { page, control } = await openRouted(relaunch);
  const notes = stageNotes(page);
  await expect(notes).toHaveText(BODY);
  await expect(page.locator(t('ade-stage-not-now'))).toBeVisible();

  await notes.fill(`${BODY} Check C.`);
  await page.locator(t('ade-stage-move')).click();
  expect(await stepDoneArgs(control)).toEqual({
    taskId: 'T_alerts',
    notes: `${BODY} Check C.`,
  });
});

// Backend half: adeflow TestHandoverEachRepo. The recorded each-repo board holds one draft per
// branch; the contract moves with SetTaskStep, here the manual Spec step moves with StepDone.
function eachRepoDrafts(): HandoverFx[] {
  const board = contract<{ tasks: { handoverDrafts: HandoverFx[] }[] }>(
    'ade-handover-each-repo',
    'AdeTaskService.Board#drafts',
  );
  const drafts = board.tasks[0]?.handoverDrafts ?? [];
  if (drafts.length !== 2) throw new Error('contract board lacks two drafts');
  return drafts.map((d, i) => ({
    ...d,
    id: `h_each_${i}`,
    taskId: 'T_alerts',
    fromStepId: 'spec',
    fromStepName: 'Spec',
  }));
}

test('contract: each-repo drafts show per branch and Move hands both over', async ({
  relaunch,
}) => {
  const drafts = eachRepoDrafts();
  const joined = contract<{ handoverIn: { body: string } }>(
    'ade-handover-each-repo',
    'AdeTaskService.SetTaskStep',
  ).handoverIn.body;
  const entry = routed('handover', 'T_alerts');
  const { window: page, control } = await openPlan(relaunch, [
    ...eachRepoSnapshots(drafts),
    { channel: IPC.promptsList, response: [entry] },
  ]);
  await emitPrompts(page, [entry]);
  await expect(page.locator(t('ade-stage-dialog'))).toBeVisible();
  const notes = stageNotes(page);
  await expect(notes).toContainText('API: endpoint added.');
  await expect(notes).toContainText('WEB: form wired.');
  // The editor renders the `## label` headings, so compare without the markers.
  const flat = (x: string) => x.replace(/^## /gm, '').replace(/\s+/g, ' ');
  expect(flat(await notes.innerText())).toBe(flat(joined));
  await page.locator(t('ade-stage-move')).click();
  expect(await stepDoneArgs(control)).toEqual({ taskId: 'T_alerts' });
});

test('the Notes chain lists one draft entry per branch with its label', async ({ relaunch }) => {
  const drafts = eachRepoDrafts();
  const { window: page } = await openPlan(relaunch, eachRepoSnapshots(drafts));
  await openTask(page, 'T_alerts');
  await page.locator(t('ade-panel-tab-details')).click();
  const entries = page.locator(t('ade-task-chain')).locator(t('ade-handover-draft'));
  await expect(entries).toHaveCount(2);
  await expect(entries.nth(0).locator(t('ade-handover-title'))).toContainText('api · feat/api-one');
  await expect(entries.nth(1).locator(t('ade-handover-title'))).toContainText('web · feat/web-one');
});

test('a stale board still shows the draft text in the dialog first frame', async ({ relaunch }) => {
  // The board snapshot lacks the draft; only the handovers read has it.
  const entry = routed('handover', 'T_alerts');
  const { window: page } = await openPlan(relaunch, [
    ...snapshots(() => {}),
    { channel: IPC.promptsList, response: [entry] },
  ]);
  await armFirstFrame(page, 'ade-stage-dialog', 'ade-stage-notes');
  await emitPrompts(page, [entry]);
  const frame = await firstFrame(page);
  expect(framesLate(frame)).toBe(0);
  expect(frame.textAtDialogFrame).toContain(BODY);
  await expect(page.locator(t('ade-stage-notes')).locator('.ProseMirror')).toHaveText(BODY);
});

test('a board push while the dialog is open keeps the typed notes', async ({ relaunch }) => {
  const { page, control } = await openRouted(relaunch);
  const notes = stageNotes(page);
  await notes.fill(`${BODY} Typed.`);
  const before = calls(control, IPC.adeTaskHandovers).length;
  await emitWailsEvent(page, IPC.adeTaskBoardChanged, null);
  // The push refetches the handovers read; the dialog must not close and reseed meanwhile.
  await expect.poll(() => calls(control, IPC.adeTaskHandovers).length).toBeGreaterThan(before);
  await expect(page.locator(t('ade-stage-dialog'))).toBeVisible();
  await expect(notes).toHaveText(`${BODY} Typed.`);
});

test('Move with the draft untouched sends no notes', async ({ relaunch }) => {
  const { page, control } = await openRouted(relaunch);
  await page.locator(t('ade-stage-move')).click();
  expect(await stepDoneArgs(control)).toEqual({ taskId: 'T_alerts' });
});

test('Not now keeps the draft and sends DismissHandover', async ({ relaunch }) => {
  const { page, control } = await openRouted(relaunch);
  await page.locator(t('ade-stage-not-now')).click();
  await expect.poll(() => calls(control, IPC.adeTaskDismissHandover)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskDismissHandover)[0]?.args).toEqual({ taskId: 'T_alerts' });
  expect(calls(control, IPC.adeTaskStepDone)).toHaveLength(0);
  await expect(page.locator(t('ade-stage-dialog'))).toBeHidden();
});

test('the step mover opens the dialog and sends SetTaskStep with the typed notes', async ({
  relaunch,
}) => {
  const { window: page, control } = await openPlan(relaunch, snapshots(withDraft));
  await openTask(page, 'T_auth');
  await page.locator(t('ade-step-back')).click();
  const notes = stageNotes(page);
  await expect(notes).toHaveText('');
  await notes.fill('Redo the PR text.');
  await page.locator(t('ade-stage-move')).click();
  await expect.poll(() => calls(control, IPC.adeTaskSetTaskStep)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskSetTaskStep)[0]?.args).toMatchObject({
    taskId: 'T_auth',
    stepId: 'pr',
    notes: 'Redo the PR text.',
  });
});

test('a refused move reopens the stage dialog with the typed notes', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, [
    ...snapshots(withDraft),
    { channel: IPC.adeTaskSetTaskStep, error: { code: 'invalid', message: 'step moved on' } },
  ]);
  await openTask(page, 'T_auth');
  await page.locator(t('ade-step-back')).click();
  const notes = stageNotes(page);
  await notes.fill('Redo the PR text.');
  await page.locator(t('ade-stage-move')).click();
  await expect.poll(() => calls(control, IPC.adeTaskSetTaskStep)).toHaveLength(1);
  await expect(page.locator('[data-sonner-toast]')).toContainText('step moved on');
  await expect(page.locator(t('ade-stage-dialog'))).toBeVisible();
  await expect(notes).toHaveText('Redo the PR text.');
});

test('a second Move while the first still runs is disabled and sends nothing', async ({
  relaunch,
}) => {
  const { window: page, control } = await openPlan(relaunch, [
    ...snapshots(withDraft),
    { channel: IPC.adeTaskSetTaskStep, hold: true, response: null },
  ]);
  await openTask(page, 'T_auth');
  await page.locator(t('ade-step-back')).click();
  await stageNotes(page).fill('First notes.');
  await page.locator(t('ade-stage-move')).click();
  await expect.poll(() => calls(control, IPC.adeTaskSetTaskStep)).toHaveLength(1);
  await page.locator(t('ade-step-back')).click();
  await stageNotes(page).fill('Second notes.');
  await expect(page.locator(t('ade-stage-move'))).toBeDisabled();
  expect(calls(control, IPC.adeTaskSetTaskStep)).toHaveLength(1);
  control.release(IPC.adeTaskSetTaskStep);
});

test('Task tab shows no handover; Notes lists the draft and moves; an edit sends UpdateHandover', async ({
  relaunch,
}) => {
  const { handed } = recorded();
  const { window: page, control } = await openPlan(relaunch, snapshots(withDraft));
  await openTask(page, 'T_alerts');
  await expect(page.locator(t('ade-main-tab'))).toBeVisible();
  await expect(page.locator(t('ade-main-tab'))).not.toContainText(BODY);
  await expect(page.locator(t('ade-task-handover-row'))).toHaveCount(0);
  await page.locator(t('ade-panel-tab-details')).click();
  const list = page.locator(t('ade-task-chain'));
  await expect(list.locator(t('ade-handover-draft'))).toContainText(BODY);
  await expect(list.locator(t('ade-handover-row'))).toHaveCount(handed.length);
  await expect(list.locator(t('ade-handover-row')).first()).toContainText(handed[0]?.body ?? '');

  await list.locator(t('ade-handover-row')).first().locator(t('ade-handover-edit')).click();
  await list.locator(t('ade-handover-text')).locator('.ProseMirror').fill('Corrected note.');
  await list.locator(t('ade-handover-save')).click();
  await expect.poll(() => calls(control, IPC.adeTaskUpdateHandover)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskUpdateHandover)[0]?.args).toEqual({
    id: 'h_0',
    body: 'Corrected note.',
    updatedAt: expect.any(Number),
  });
});

test('Move on in the Notes tab opens the stage dialog', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, snapshots(withDraft));
  await openTask(page, 'T_alerts');
  await page.locator(t('ade-panel-tab-details')).click();
  await page.locator(t('ade-handover-move-on')).click();
  await expect(page.locator(t('ade-stage-dialog'))).toBeVisible();
  await expect(page.locator(t('ade-stage-not-now'))).toHaveCount(0);
});

test('the Run dialog shows the handover the step gets', async ({ relaunch }) => {
  const { handed } = recorded();
  const { window: page } = await openPlan(
    relaunch,
    runHandoverSnapshots((a) => {
      a.notes = 'Mind the rate limit.';
    }),
  );
  await openRunDialog(page);
  const dialog = page.locator(t('ade-run-dialog'));
  await expect(dialog.locator(t('ade-run-handover'))).toContainText('Handover from Spec');
  await expect(dialog.locator(t('ade-run-handover'))).toContainText(handed[0]?.body ?? '');
  await expect(dialog.locator(t('ade-run-notes'))).toContainText('Mind the rate limit.');
});

test('handover text selects and copies: Details chain body and Run dialog card', async ({
  relaunch,
}) => {
  const { handed } = recorded();
  const first = handed[0]?.body ?? '';
  const { window: page } = await openPlan(relaunch, snapshots(withDraft));
  await openTask(page, 'T_alerts');
  await page.locator(t('ade-panel-tab-details')).click();
  const list = page.locator(t('ade-task-chain'));

  const row = list.locator(t('ade-handover-row')).first();
  const prose = row.locator(t('ade-handover-body'));
  // `auto` on .ProseMirror resolves to the wrapper's value, so the wrapper carries the opt-in.
  await expect(row.locator(t('ade-notes-editor'))).toHaveCSS('user-select', 'text');
  expect(await dragAcross(page, prose)).toContain(first.split('\n')[0]?.trim() ?? first);

  const clipboard = await stubClipboard(page);
  const copyBtn = list.locator(t('ade-handover-draft')).locator(t('ade-handover-copy'));
  await copyBtn.click();
  await expect.poll(clipboard).toEqual([BODY]);
  await expect(copyBtn.locator('.codicon-check')).toBeVisible();

  await row.locator(t('ade-handover-edit')).click();
  await expect(row.locator(t('ade-handover-copy'))).toHaveCount(0);
});

test('the Run dialog handover card selects', async ({ relaunch }) => {
  const { handed } = recorded();
  const { window: page } = await openPlan(relaunch, runHandoverSnapshots());
  await openRunDialog(page);
  const card = page.locator(t('ade-run-handover')).locator('[data-slot="code-block"]');
  const selected = await dragAcross(page, card);
  expect(selected).toContain((handed[0]?.body ?? '').split('\n')[0]?.trim());
});
