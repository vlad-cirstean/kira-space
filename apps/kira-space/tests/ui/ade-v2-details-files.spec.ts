import { expect } from '@workbench/testing/ui/driver/expect';
import { part } from '@workbench/testing/ui/driver/parts';
import { test } from './fixtures';
import { openActivity, openPlan, openTask } from './support/adeV2';
import { t } from './support/capture';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';
import { row } from './support/links';
import type { ControlSnapshot } from './support/types';

// Task files: notes, the agent's link and draft, only the user's own notes editable. Contract
// ade-details-files; backend half adeflow TestDetailsFiles.

const TASK = 'T_alerts';
const SCENARIO = 'ade-details-files';

interface ChainFx {
  id: string;
  taskId: string;
  body: string;
  source: string;
  state: string;
}
interface ArtifactFx {
  id: string;
  kind: string;
  title: string;
  source: string;
}

function chain(key: string): ChainFx[] {
  const fx = contract<{ handovers: ChainFx[] }>(SCENARIO, `AdeTaskService.Handovers#${key}`);
  return fx.handovers.map((h, i) => ({ ...h, id: `h_${i}`, taskId: TASK }));
}

const chainSnapshot = (key: string): ControlSnapshot => ({
  channel: IPC.adeTaskHandovers,
  response: { handovers: chain(key) },
});

test('contract: the chain shows the note and the agent draft; Add note sends the contract args', async ({
  relaunch,
}) => {
  const args = {
    ...contract<{ taskId: string; body: string }>(SCENARIO, 'args:AdeTaskService.AddNote'),
    taskId: TASK,
  };
  const { window: page, control } = await openPlan(relaunch, [
    chainSnapshot('draft'),
    { channel: IPC.adeTaskAddNote, response: chain('draft')[0] },
  ]);
  await openActivity(page, TASK);
  const entries = page.locator(`${t('ade-task-chain')} [data-author]`);
  await expect(entries).toHaveCount(2);
  await expect(entries.nth(0)).toContainText('Form wired; validation missing.');
  await expect(entries.nth(1)).toContainText(args.body);
  await page.locator(t('ade-note-add')).click();
  await page.locator(`${t('ade-note-composer')} ${part('rich-editor')}`).click();
  await page.keyboard.type(args.body);
  await page.keyboard.press('Meta+Enter');
  await expect.poll(() => calls(control, IPC.adeTaskAddNote)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskAddNote)[0]?.args).toEqual(args);
});

test('contract: the link an agent filed in links.yaml shows as a row', async ({ relaunch }) => {
  const listed = contract<{ artifacts: ArtifactFx[] }>(SCENARIO, 'AdeTaskService.Artifacts#link');
  const agent = listed.artifacts.find((a) => a.source === 'agent');
  if (!agent) throw new Error('contract has no agent link');
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskArtifacts, response: { artifacts: listed.artifacts, gaps: [] } },
  ]);
  await openTask(page, TASK);
  await expect.poll(() => calls(control, IPC.adeTaskArtifacts)).not.toHaveLength(0);
  await expect(row(page, agent.title)).toBeVisible();
});

test('contract: another agent edit of an older note lands in the chain with no approval', async ({
  relaunch,
}) => {
  const { window: page, control } = await openPlan(relaunch, [chainSnapshot('otherAgentEdit')]);
  await openActivity(page, TASK);
  const entries = page.locator(`${t('ade-task-chain')} [data-author]`);
  await expect(entries.filter({ hasText: 'Agent note, edited.' })).toHaveCount(1);
  await expect(page.locator(t('approvals-dialog'))).toHaveCount(0);
  expect(calls(control, IPC.approvalsAnswer)).toHaveLength(0);
});

test("contract: only the user's own note offers Edit; Save sends the contract args", async ({
  relaunch,
}) => {
  const own = contract<{ id: string; body: string }>(
    SCENARIO,
    'args:AdeTaskService.UpdateHandover#ownNote',
  );
  const { window: page, control } = await openPlan(relaunch, [chainSnapshot('otherAgentEdit')]);
  await openActivity(page);
  const entries = page.locator(`${t('ade-task-chain')} [data-author]`);
  const agent = entries.filter({ hasText: 'Agent note, edited.' });
  await expect(agent).toHaveCount(1);
  await expect(agent).toHaveAttribute('data-author', 'agent');
  await expect(agent.locator(t('ade-handover-edit'))).toHaveCount(0);
  const mine = page.locator(`${t('ade-task-chain')} [data-author="user"]`);
  await expect(mine.last().locator(t('ade-handover-edit'))).toHaveCount(1);
  await mine.last().locator(t('ade-handover-edit')).click();
  await mine.last().locator(part('rich-editor')).fill(own.body);
  await mine.last().locator(t('ade-handover-save')).click();
  await expect.poll(() => calls(control, IPC.adeTaskUpdateHandover)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskUpdateHandover)[0]?.args).toMatchObject({ body: own.body });
});
