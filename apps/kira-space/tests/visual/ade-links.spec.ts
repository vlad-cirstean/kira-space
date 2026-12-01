import { expect, test } from '../ui/fixtures';
import { openDetails, openPlan, openTask } from '../ui/support/adeV2';
import { contract } from '../ui/support/contract';
import { IPC } from '../ui/support/ipcChannels';
import { openCard } from '../ui/support/links';

// Link strip baselines: the Details sections with eight links, the open change request card, related rows
// and a realistic task wide (Details tab) and narrow (stage dialog). Baselines are recorded in PR CI.

interface ArtifactFx {
  id: string;
  source: string;
  foundIn?: { state: string }[];
}

const artifacts = () =>
  contract<{ artifacts: ArtifactFx[] }>(
    'ade-details-links',
    'AdeTaskService.Artifacts',
  ).artifacts.map((a, i) => ({ ...a, id: a.source === 'user' ? `a_${i}` : '' }));

test('the link strip with eight links', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskArtifacts, response: { artifacts: artifacts(), gaps: [] } },
  ]);
  await openDetails(page);
  const strip = page.locator('[data-testid="ade-links"]');
  await expect(strip).toBeVisible();
  await expect(strip).toHaveScreenshot('ade-links.png');
});

test('the open change request card', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskArtifacts, response: { artifacts: artifacts(), gaps: [] } },
  ]);
  await openDetails(page);
  const card = await openCard(page, 'api!9');
  await expect(card).toBeVisible();
  await expect(card).toHaveScreenshot('ade-links-card.png');
});

test('the related links', async ({ relaunch }) => {
  const found = contract<{ artifacts: ArtifactFx[] }>(
    'ade-found-links',
    'AdeTaskService.Artifacts#promoted',
  ).artifacts.map((a, i) => ({
    ...a,
    id: a.source === 'user' || a.source === 'agent' ? `a_${i}` : '',
  }));
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskArtifacts, response: { artifacts: found, gaps: [] } },
  ]);
  await openDetails(page);
  const strip = page.locator('[data-testid="ade-links"]');
  await expect(strip).toBeVisible();
  await expect(strip).toHaveScreenshot('ade-links-related.png');
});

// A realistic task: the categories contract (pull requests, tickets, branch, docs, chat, design, other).
const sample = () =>
  contract<{ artifacts: ArtifactFx[] }>(
    'ade-link-categories',
    'AdeTaskService.Artifacts',
  ).artifacts.map((a, i) => ({
    ...a,
    id: a.source === 'user' || a.source === 'agent' ? `a_${i}` : '',
  }));

test('the link sections of a realistic task, wide', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskArtifacts, response: { artifacts: sample(), gaps: [] } },
  ]);
  await openDetails(page);
  const strip = page.locator('[data-testid="ade-links"]');
  await expect(strip.locator('[data-testid="ade-links-section"]').first()).toBeVisible();
  await expect(strip).toHaveScreenshot('ade-links-sections-wide.png');
});

test('the link sections of a realistic task, narrow stage dialog', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskArtifacts, response: { artifacts: sample(), gaps: [] } },
  ]);
  await openTask(page, 'T_auth');
  await page.locator('[data-testid="ade-step-back"]').click();
  const links = page.locator('[data-testid="ade-stage-dialog"] [data-testid="ade-stage-links"]');
  await expect(links.locator('[data-testid="ade-links-section"]').first()).toBeVisible();
  await expect(links).toHaveScreenshot('ade-links-sections-narrow.png');
});
