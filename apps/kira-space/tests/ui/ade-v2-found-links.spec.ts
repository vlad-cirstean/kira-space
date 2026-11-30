import type { Page } from '@playwright/test';
import { expect, test } from './fixtures';
import { openDetails, openPlan } from './support/adeV2';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';
import { openCard, row, section } from './support/links';

// Links found in notes and handovers: the category sections, provenance, promote and dismiss. UI half of
// contract ade-found-links; backend half: flows/adeflow TestFoundLinks (foundlinks_test.go).

const t = (id: string) => `[data-testid="${id}"]`;

interface ArtifactFx {
  id: string;
  source: string;
  url: string;
  title: string;
}

/** Stored rows get distinct ids: the contract masks them. Found links stay detected (no id). */
function listed(key: string): ArtifactFx[] {
  return contract<{ artifacts: ArtifactFx[] }>('ade-found-links', key).artifacts.map((a, i) => ({
    ...a,
    id: a.source === 'user' || a.source === 'agent' ? `a_${i}` : '',
  }));
}

const result = (key: string) => ({ artifacts: listed(key), gaps: [] });

const initial = () => ({
  channel: IPC.adeTaskArtifacts,
  response: result('AdeTaskService.Artifacts#initial'),
});

const found = (page: Page) => page.locator(`${t('ade-links-row')}[data-origin="found"]`);

test('contract: found links draw as related rows in their category sections', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, [initial()]);
  await openDetails(page);
  await expect(found(page)).toHaveCount(4);
  await expect(found(page).and(page.locator('[data-tier="related"]'))).toHaveCount(4);
  const where: [string, string][] = [
    ['https://docs.google.com/document/d/f1/edit', 'docs'],
    ['https://forge.test/acme/api/-/merge_requests/21', 'changeRequest'],
    ['https://ex.test/a', 'other'],
    ['https://ex.test/b', 'other'],
  ];
  for (const [url, category] of where) {
    await expect(row(section(page, category), url)).toHaveAttribute('data-origin', 'found');
  }
  // The user's Spec doc is stored and not the task's own: related too, but a stored row.
  await expect(row(section(page, 'docs'), 'Spec')).toHaveAttribute('data-origin', 'stored');
  // A found link has no main card: only slots, detected rows and own change requests do.
  await expect(section(page, 'changeRequest').locator(t('ade-links-main'))).toHaveCount(0);
});

test('contract: the card lists the sources; adding to links sends AddLink and main takes over', async ({
  relaunch,
}) => {
  const sent = contract<{ taskId: string; text: string }>(
    'ade-found-links',
    'args:AdeTaskService.AddLink',
  );
  const { window: page, control } = await openPlan(relaunch, [initial()]);
  await openDetails(page);
  const card = await openCard(page, 'https://ex.test/a');
  await expect(card.locator(t('ade-links-card-found')).locator('li')).toHaveCount(2);
  await expect(card.locator(t('ade-links-card-found'))).toContainText('Handover Work to Ship');
  await expect(card.locator(t('ade-links-card-edit'))).toHaveCount(0);
  await expect(card.locator(t('ade-links-card-remove'))).toHaveCount(0);
  await expect(card.locator(t('ade-links-card-kind'))).toHaveCount(0);
  await page.keyboard.press('Escape');

  const design = await openCard(page, 'Design');
  control.respond(IPC.adeTaskArtifacts, result('AdeTaskService.Artifacts#promoted'));
  await design.locator(t('ade-links-card-promote')).click();
  await expect.poll(() => calls(control, IPC.adeTaskAddLink)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskAddLink)[0]?.args).toEqual({ ...sent, taskId: 'T_alerts' });

  await expect(found(page)).toHaveCount(2);
  // Design (the user's) and B (the agent's) are stored rows now, no longer found.
  await expect(row(section(page, 'docs'), 'Design')).toHaveAttribute('data-origin', 'stored');
  await expect(row(section(page, 'other'), 'B')).toHaveAttribute('data-origin', 'stored');
  const b = await openCard(page, 'B');
  await expect(b.locator(t('ade-links-card-source'))).toHaveText('Agent');
});

test('contract: dismiss sends DismissFoundLink and the link leaves the list', async ({
  relaunch,
}) => {
  const sent = Object.keys(
    contract<Record<string, unknown>>('ade-found-links', 'args:AdeTaskService.DismissFoundLink'),
  );
  const url = contract<{ url: string }>(
    'ade-found-links',
    'args:AdeTaskService.DismissFoundLink',
  ).url;
  const { window: page, control } = await openPlan(relaunch, [initial()]);
  await openDetails(page);
  const card = await openCard(page, 'api!21');
  control.respond(IPC.adeTaskArtifacts, result('AdeTaskService.Artifacts#dismissed'));
  await card.locator(t('ade-links-card-dismiss')).click();
  await expect.poll(() => calls(control, IPC.adeTaskDismissFoundLink)).toHaveLength(1);
  const args = calls(control, IPC.adeTaskDismissFoundLink)[0]?.args as Record<string, unknown>;
  expect(args).toEqual({ taskId: 'T_alerts', url });
  expect(Object.keys(args).sort()).toEqual([...sent].sort());
  await expect(row(page, 'api!21')).toHaveCount(0);
});

test('an archived task shows found links with no promote or dismiss', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [initial()]);
  await page.locator(t('ade-archived-find')).click();
  await page.locator(`${t('ade-archived-find-item')}[data-task-id="H_1"]`).click();
  await page.locator(t('ade-panel-tab-details')).click();
  await expect(found(page)).toHaveCount(4);
  const card = await openCard(page, 'Design');
  await expect(card.locator(t('ade-links-card-found'))).toBeVisible();
  await expect(card.locator(t('ade-links-card-promote'))).toHaveCount(0);
  await expect(card.locator(t('ade-links-card-dismiss'))).toHaveCount(0);
});
