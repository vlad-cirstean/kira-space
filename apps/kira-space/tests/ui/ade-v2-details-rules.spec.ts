import { expect, test } from './fixtures';
import { openActivity, openPlan, openTask } from './support/adeV2';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';
import { row } from './support/links';

// Every agent write lands: no approval, no auto-accept line, no Undo. An outside save is a disk
// banner row. Contract ade-details-rules; backend half: flows/adeflow TestDetailsWritesLand.

const t = (id: string) => `[data-testid="${id}"]`;
const TASK = 'T_alerts';
const SCENARIO = 'ade-details-rules';

interface DiskFx {
  path: string;
  state: string;
  diff: string;
}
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

test('contract: a save from outside shows as a banner row with Accept and Discard, no approval', async ({
  relaunch,
}) => {
  const changes = contract<DiskFx[]>(SCENARIO, 'AdeTaskService.DetailsDiskChanges#outside');
  const [change] = changes;
  if (!change) throw new Error('contract has no outside change');
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskDetailsDiskChanges, response: changes },
  ]);
  await openActivity(page, TASK);
  await expect(page.locator(t('ade-details-disk-banner'))).toBeVisible();
  await page.locator(t('ade-details-disk-review')).click();
  const file = page.locator(t('ade-details-disk-file'));
  await expect(file).toContainText(change.path);
  await expect(file.locator(t('ade-details-disk-accept'))).toBeVisible();
  await expect(file.locator(t('ade-details-disk-discard'))).toBeVisible();
  await expect(page.locator(t('approvals-dialog'))).toHaveCount(0);
  expect(calls(control, IPC.approvalsAnswer)).toHaveLength(0);
});
