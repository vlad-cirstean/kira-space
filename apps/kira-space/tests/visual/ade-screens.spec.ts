// ADE screens no other look state draws, fed by the UI specs' contracts. No committed picture.
import { expect, look, test } from '../ui/fixtures';
import {
  archivedTaskFx,
  openPlan,
  openSessions,
  openWorkflows,
  selectTask,
} from '../ui/support/adeV2';
import { contract } from '../ui/support/contract';
import { IPC } from '../ui/support/ipcChannels';

test('ade workflows list', async ({ relaunch }) => {
  const listing = contract('ade-playbooks', 'AdeTaskService.Workflows#playbooks');
  const { window: page } = await openWorkflows(relaunch, [
    { channel: IPC.adeTaskWorkflows, response: listing },
  ]);
  await expect(page.locator('[data-testid="ade-wf-row"]')).toHaveCount(3);
  await look(page, 'ade-workflows.png');
});

const t = (id: string) => `[data-testid="${id}"]`;

const agentContext = {
  folder: 'agent',
  file: 'context.md',
  path: '~/.kira-space/config/agent/context.md',
  exists: true,
  text: 'Use tabs.\nRun the checks before you commit.\n',
  hash: 'h1',
  editable: true,
  problem: null,
  lastGood: false,
  maxBytes: 32768,
  keepsOnResume: [],
};

const AGENT_CONTROL = [
  { channel: IPC.agentContextGet, response: agentContext },
  { channel: IPC.agentPortList, response: [] },
  { channel: IPC.agentSettingsGet, response: contract('agent-settings', 'view') },
];

test('ade task panel: Activity tab', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskTimeline, response: contract('ade-timeline', 'TaskTimeline') },
  ]);
  await selectTask(page, 'T_alerts');
  await page.locator(t('ade-panel-tab-activity')).click();
  await expect(page.locator(t('ade-activity-tab'))).toBeVisible();
  await look(page, 'ade-panel-activity.png');
});

test('ade task panel: side hidden', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await openSessions(page, 'T_bill');
  await page.locator(t('ade-side-toggle')).click();
  await expect(page.locator(t('ade-task-side'))).toHaveCount(0);
  await look(page, 'ade-panel-side-hidden.png');
});

test('ade task panel: sessions', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await openSessions(page, 'T_bill');
  await look(page, 'ade-panel-sessions.png');
});

test('ade task panel: failed setup', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await selectTask(page, 'T_search');
  await expect(page.locator(t('ade-worktree-setup'))).toBeVisible();
  await look(page, 'ade-panel-setup.png');
});

test('ade archived finder', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await page.locator(t('ade-archived-find')).click();
  await expect(page.locator('[data-testid^="ade-archived-find-option-"]')).toHaveCount(5);
  await look(page, 'ade-archived-find.png');
});

test('ade archived task', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskArchivedTask, response: archivedTaskFx('H_5') },
  ]);
  await page.locator(t('ade-archived-find')).click();
  await page.locator(t('ade-archived-find-option-H_5')).click();
  await expect(page.locator(t('ade-history-bar'))).toBeVisible();
  await expect(page.locator(t('ade-panel-title'))).toBeVisible();
  await look(page, 'ade-archived-task.png');
});

test('ade agent config: context', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, AGENT_CONTROL);
  await page.locator(t('ade-tab-agents')).click();
  await expect(page.locator(t('ade-context'))).toBeVisible();
  await look(page, 'ade-agents-context.png');
});

test('ade agent config: settings', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, AGENT_CONTROL);
  await page.locator(t('ade-tab-agents')).click();
  await page.locator(t('ade-agents-tab-settings')).click();
  await expect(page.locator(t('ade-settings-note'))).toBeVisible();
  await look(page, 'ade-agents-settings.png');
});
