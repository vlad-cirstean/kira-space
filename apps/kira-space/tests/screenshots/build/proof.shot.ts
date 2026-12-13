import type { Page } from '@playwright/test';
import { expect, type Relaunch, test } from '../../ui/fixtures';
import { openProofWindow } from '../../ui/studio/support/proof';
import type { ControlSnapshot } from '../../ui/support/types';
import {
  STORY,
  STORY_LAUNCH,
  storyBoard,
  storyProof,
  storyProofChain,
} from '../support/buildStory';
import { shoot } from '../support/shoot';

const t = (id: string) => `[data-testid="${id}"]`;
const ready = (page: Page) =>
  expect(page.locator('[data-testid="proof-step"][data-ready="true"]').first()).toBeVisible({
    timeout: 20_000,
  });
const tab = (page: Page, title: string) => page.locator(t('tab'), { hasText: title });

async function openProof(relaunch: Relaunch, url: string, control: ControlSnapshot[]) {
  const { window: win } = await relaunch({ ...STORY_LAUNCH, control, timezoneId: 'UTC' });
  await openProofWindow(win, url);
  await ready(win);
  await expect(win.locator(t('ade-task-band'))).toBeVisible();
  return win;
}

test('build proof window', async ({ relaunch, uiServer, consoleErrors }) => {
  const win = await openProof(relaunch, uiServer.url, storyProof());
  await expect(win.locator(t('proof-step-result'))).toContainText('10482');
  await shoot(win, 'build-proof-window', consoleErrors);

  await tab(win, 'Exports per day').click();
  await expect(win.locator(t('proof-markdown'))).toBeVisible();
  await ready(win);
  await shoot(win, 'build-proof-markdown', consoleErrors);

  await tab(win, 'Export flow').click();
  await expect(win.locator(`${t('proof-diagram')} svg`)).toBeVisible();
  await ready(win);
  await shoot(win, 'build-proof-diagram', consoleErrors);
});

test('build proof compare', async ({ relaunch, uiServer, consoleErrors }) => {
  const win = await openProof(relaunch, uiServer.url, storyProof(true));
  await expect(win.locator(t('proof-change-step-2'))).toHaveAttribute('data-diff', 'changed');
  await win.locator(t('proof-view-compare')).click();
  await tab(win, 'Exports per day').click();
  await expect(win.locator(`${t('proof-compare-new')} ${t('proof-markdown')}`)).toBeVisible();
  await ready(win);
  await shoot(win, 'build-proof-compare', consoleErrors);
});

test('build proof chain', async ({ relaunch, consoleErrors }) => {
  const { window: win } = await relaunch({
    ...STORY_LAUNCH,
    control: storyBoard(storyProofChain()),
  });
  await win.locator(t('ade-plan')).waitFor();
  await win
    .locator(`${t('ade-card')}[data-task-id="${STORY.taskId}"] ${t('ade-card-head')}`)
    .click();
  await win.locator(t('ade-panel-tab-activity')).click();
  await expect(win.locator(t('ade-proof-entry'))).toBeVisible();
  await shoot(win, 'build-proof-chain', consoleErrors);
});
