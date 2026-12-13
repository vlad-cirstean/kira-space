import { expect, test } from './fixtures';
import { type AdeBoardFx, adeBoard, openPlan, openTask } from './support/adeV2';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';
import type { ControlSnapshot } from './support/types';

// Handover drafts in the Notes chain. Backend half:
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

// Backend half: adeflow TestHandoverEachRepo. The recorded each-repo board holds one draft per
// branch.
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

test('Task tab shows no handover; Notes lists the draft; an edit sends UpdateHandover', async ({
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
