import { expect } from '@workbench/testing/ui/driver/expect';
import { test } from './fixtures';
import { openActivity, openPlan, openTask } from './support/adeV2';
import { t } from './support/capture';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';
import { row } from './support/links';

// Every agent write lands: no approval, no auto-accept line, no Undo, and the agent's notes are
// read-only for the user. Contract ade-details-rules; backend half: flows/adeflow
// TestDetailsWritesLand.

const TASK = 'T_alerts';
const SCENARIO = 'ade-details-rules';

interface ArtifactFx {
  title: string;
  source: string;
}

test('contract: another agent link edit lands as a row with no approval', async ({ relaunch }) => {
  const { artifacts } = contract<{ artifacts: ArtifactFx[] }>(
    SCENARIO,
    'AdeTaskService.Artifacts#otherAgentLink',
  );
  const link = artifacts.find((a) => a.source === 'agent');
  if (!link) throw new Error('contract has no agent link');
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskArtifacts, response: { artifacts, gaps: [] } },
  ]);
  await openTask(page, TASK);
  await expect(row(page, link.title)).toBeVisible();
  await expect(page.locator(t('approvals-dialog'))).toHaveCount(0);
  expect(calls(control, IPC.approvalsAnswer)).toHaveLength(0);
});

test('contract: a landed write leaves no auto-accept entry and no Undo in the timeline', async ({
  relaunch,
}) => {
  const timeline = contract<object>(SCENARIO, 'AdeTaskService.Timeline#landed');
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskTimeline, response: timeline },
  ]);
  await openActivity(page, TASK);
  await expect(page.locator('[data-event="auto.accept"]')).toHaveCount(0);
  await expect(page.locator(t('ade-timeline-undo'))).toHaveCount(0);
});

test("contract: another agent's note shows in the chain and offers no Edit", async ({
  relaunch,
}) => {
  const { handovers } = contract<{ handovers: { source: string; state: string; body: string }[] }>(
    SCENARIO,
    'AdeTaskService.Handovers#otherAgentNote',
  );
  const agent = handovers.find((h) => h.state === 'note' && h.source === 'agent');
  if (!agent) throw new Error('contract has no agent note');
  const { window: page, control } = await openPlan(relaunch, [
    {
      channel: IPC.adeTaskHandovers,
      response: { handovers: handovers.map((h, i) => ({ ...h, id: `h_${i}`, taskId: TASK })) },
    },
  ]);
  await openActivity(page, TASK);
  const entry = page.locator(`${t('ade-task-chain')} [data-author="agent"]`).filter({
    hasText: agent.body,
  });
  await expect(entry).toHaveCount(1);
  await expect(entry.locator(t('ade-handover-edit'))).toHaveCount(0);
  await expect(page.locator(t('approvals-dialog'))).toHaveCount(0);
  expect(calls(control, IPC.approvalsAnswer)).toHaveLength(0);
});
