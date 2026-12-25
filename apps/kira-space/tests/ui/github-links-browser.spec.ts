import { expect, test } from './fixtures';
import { adeFixture, openPlan, openTask, selectTask } from './support/adeV2';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';
import { linkSnapshots, openIn } from './support/links';

// Contract github-links-browser; backend half: flows/githostflow TestGitHubLinksOpenInBrowser.

const t = (id: string) => `[data-testid="${id}"]`;
const S = 'github-links-browser';
const PILLS: [text: string, name: string][] = [
  ['#13', 'pr13'],
  ['#14', 'pr14'],
  ['#15', 'pr15'],
  ['api!7', 'azure'],
  ['PAY-9', 'jira'],
];

interface ArtifactFx {
  kind: string;
  url: string;
  source: string;
}
interface Links {
  hostUrl: string;
  hostLink: unknown;
  jira: unknown;
}

const links = contract<Links>(S, 'Task#links');
const openArgs = (name: string) =>
  contract<{ url: string }>(S, `args:LinkService.OpenExternal#${name}`);

const snapshots = () =>
  linkSnapshots(
    links,
    contract<{ artifacts: ArtifactFx[] }>(S, 'AdeTaskService.Artifacts').artifacts,
  );

test('contract: a PR, merge request or Jira pill opens the link in the browser', async ({
  relaunch,
}) => {
  const { window: page, control } = await openPlan(relaunch, snapshots());
  await openTask(page, 'T_alerts');
  await openIn(page, '#12');
  await expect.poll(() => calls(control, IPC.linkOpenExternal)).toHaveLength(1);
  expect(calls(control, IPC.linkOpenExternal)[0]?.args).toEqual(openArgs('pr12'));
  for (const [i, [text, name]] of PILLS.entries()) {
    await openIn(page, text);
    await expect.poll(() => calls(control, IPC.linkOpenExternal)).toHaveLength(i + 2);
    expect(calls(control, IPC.linkOpenExternal)[i + 1]?.args).toEqual(openArgs(name));
  }
  await expect(page.locator(t('ade-links-card'))).toHaveCount(0);
  await expect(page.locator(t('ade-pr-view'))).toHaveCount(0);
  await expect(page.locator(t('ade-task-issue-view'))).toHaveCount(0);
});

test('the branch panel PR link and branch link open their pages', async ({ relaunch }) => {
  const url = 'https://github.com/acme/web-app/pull/7/changes';
  const branchUrl = 'https://github.com/acme/web-app/tree/feat/oauth-login';
  const fx = adeFixture<{ branches: Record<string, unknown>; branchUrls: Record<string, string> }>(
    'change-requests',
  );
  fx.branchUrls = { ...fx.branchUrls, b_auth: branchUrl };
  fx.branches.b_auth = {
    number: 7,
    title: 'Fix login',
    state: 'Open',
    url,
    baseRef: '',
    checksState: '',
  };
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskChangeRequests, response: fx },
    { channel: IPC.linkOpenExternal, response: null },
  ]);
  await selectTask(page, 'T_auth');
  await page.locator(t('ade-panel-tab-main')).click();
  await expect(page.locator(t('ade-pr-view'))).toHaveCount(0);
  await page.locator(`${t('ade-task-branch')}[data-branch-id="b_auth"]`).click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Open branch page' }).click();
  await expect.poll(() => calls(control, IPC.linkOpenExternal)).toHaveLength(1);
  expect(calls(control, IPC.linkOpenExternal)[0]?.args).toEqual({ url: branchUrl });
  await page
    .locator(`${t('ade-task-branch-pr')}[data-branch-id="b_auth"]`)
    .getByRole('link')
    .click();
  await expect.poll(() => calls(control, IPC.linkOpenExternal)).toHaveLength(2);
  expect(calls(control, IPC.linkOpenExternal)[1]?.args).toEqual({ url });
});
