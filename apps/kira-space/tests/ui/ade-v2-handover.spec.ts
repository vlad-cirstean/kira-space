import { expect } from '@workbench/testing/ui/driver/expect';
import { part } from '@workbench/testing/ui/driver/parts';
import { test } from './fixtures';
import { type AdeBoardFx, adeBoard, openPlan, openTask } from './support/adeV2';
import { t } from './support/capture';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';
import type { ControlSnapshot } from './support/types';

// Handover drafts in the Notes chain. Contract ade-notes; backend half: adeflow TestUnifiedNotes.

interface HandoverFx {
  id: string;
  taskId: string;
  body: string;
  source: string;
  state: string;
}

function recorded(): { draft: HandoverFx; notes: HandoverFx[] } {
  const board = contract<{ tasks: { handoverDrafts: HandoverFx[] }[] }>(
    'ade-notes',
    'AdeTaskBoard.Board#notes',
  );
  const draft = board.tasks[0]?.handoverDrafts[0];
  if (!draft) throw new Error('contract board has no draft');
  const chain = contract<{ handovers: HandoverFx[] }>(
    'ade-notes',
    'AdeTaskService.Handovers#chain',
  );
  return { draft, notes: chain.handovers.filter((h) => h.state === 'note') };
}

function alertsOf(b: AdeBoardFx): AdeBoardFx['tasks'][number] {
  const alerts = b.tasks.find((x) => x.id === 'T_alerts');
  if (!alerts) throw new Error('T_alerts missing');
  return alerts;
}

function sessionDraft(): HandoverFx {
  return { ...recorded().draft, id: 'h_draft', taskId: 'T_alerts' };
}

/** T_alerts holds the agent's draft. */
function withDraft(b: AdeBoardFx): void {
  alertsOf(b).handoverDrafts = [sessionDraft()];
}

function snapshots(edit: (b: AdeBoardFx) => void): ControlSnapshot[] {
  const { notes } = recorded();
  return [
    { channel: IPC.adeTaskBoard, response: adeBoard(edit) },
    {
      channel: IPC.adeTaskHandovers,
      response: {
        handovers: [
          sessionDraft(),
          ...notes.map((h, i) => ({ ...h, id: `h_${i}`, taskId: 'T_alerts' })),
        ],
      },
    },
  ];
}

test('Task tab shows no handover; Notes lists the draft; an edit sends UpdateHandover', async ({
  relaunch,
}) => {
  const { notes } = recorded();
  const { window: page, control } = await openPlan(relaunch, snapshots(withDraft));
  await openTask(page, 'T_alerts');
  await expect(page.locator(t('ade-main-tab'))).toBeVisible();
  await expect(page.locator(t('ade-main-tab'))).not.toContainText('Validation missing.');
  await expect(page.locator(t('ade-task-handover-row'))).toHaveCount(0);
  await page.locator(t('ade-panel-tab-activity')).click();
  const list = page.locator(t('ade-task-chain'));
  await expect(list.locator(t('ade-handover-draft'))).toContainText('Validation missing.');
  await expect(list.locator(t('ade-note-row'))).toHaveCount(notes.length);
  await expect(list.locator(t('ade-note-row')).first()).toContainText(notes[0]?.body ?? '');

  await list.locator(t('ade-note-row')).first().locator(t('ade-handover-edit')).click();
  await list.locator(t('ade-handover-text')).locator(part('rich-editor')).fill('Corrected note.');
  await list.locator(t('ade-handover-save')).click();
  await expect.poll(() => calls(control, IPC.adeTaskUpdateHandover)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskUpdateHandover)[0]?.args).toEqual({
    id: 'h_0',
    body: 'Corrected note.',
    updatedAt: expect.any(Number),
  });
});
