import { expect, test } from './fixtures';
import { openActivity, openPlan, openTask } from './support/adeV2';
import { t } from './support/capture';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';
import { linkSnapshots, openCard, row } from './support/links';

// Details links open in the system browser via LinkService.OpenExternal. Contract ade-details-open;
// backend half adeflow TestDetailsOpenExternal.

const S = 'ade-details-open';

interface ArtifactFx {
  id: string;
  kind: string;
  title: string;
  url: string;
  source: string;
}
interface Links {
  jira: unknown;
  hostUrl: string;
  hostLink: unknown;
}
interface OpenArgs {
  url: string;
}

const links = contract<Links>(S, 'Task#links');
const openArgs = (key: string) => contract<OpenArgs>(S, `args:LinkService.OpenExternal#${key}`);

const snapshots = () =>
  linkSnapshots(
    links,
    contract<{ artifacts: ArtifactFx[] }>(S, 'AdeTaskService.Artifacts').artifacts,
  );

test('contract: each link card opens in the browser', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, snapshots());
  await openTask(page, 'T_alerts');
  const rows: [string, string][] = [
    ['PAY-9', 'jira'],
    ['api!8', 'host'],
    ['api!9', 'changeRequest'],
    ['Design notes', 'doc'],
  ];
  for (const [i, [text, key]] of rows.entries()) {
    const card = await openCard(page, text);
    await card.locator(t(S)).click();
    await expect(page.locator(t('ade-links-card'))).toHaveCount(0);
    await expect.poll(() => calls(control, IPC.linkOpenExternal)).toHaveLength(i + 1);
    expect(calls(control, IPC.linkOpenExternal)[i]?.args).toEqual(openArgs(key));
  }
});

test('the change request title opens the browser', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, snapshots());
  await openTask(page, 'T_alerts');
  const card = await openCard(page, 'api!8');
  await card.locator(t('ade-links-card-title')).click();
  await expect(page.locator(t('ade-links-card'))).toHaveCount(0);
  await expect.poll(() => calls(control, IPC.linkOpenExternal)).toHaveLength(1);
  expect(calls(control, IPC.linkOpenExternal)[0]?.args).toEqual({ url: links.hostUrl });
});

test('a link without a URL has no open button', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, snapshots());
  await openTask(page, 'T_alerts');
  await expect(row(page, 'PAY-20')).toHaveCount(1);
  const card = await openCard(page, 'PAY-20');
  await expect(card.locator(t(S))).toHaveCount(0);
});

test('editing hides the button', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, snapshots());
  await openTask(page, 'T_alerts');
  const card = await openCard(page, 'Design notes');
  await expect(card.locator(t(S))).toHaveCount(1);
  await card.locator(t('ade-links-card-edit')).click();
  await expect(card.locator(t(S))).toHaveCount(0);
});

test('contract: a timeline artifact opens in the browser', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, snapshots());
  await openActivity(page);
  await page.locator(t('ade-details-timeline-toggle')).click();
  const entry = page.locator('[data-event="artifact"]', { hasText: 'Design notes' });
  await entry.locator(t(S)).click();
  await expect.poll(() => calls(control, IPC.linkOpenExternal)).toHaveLength(1);
  expect(calls(control, IPC.linkOpenExternal)[0]?.args).toEqual(openArgs('doc'));
});
