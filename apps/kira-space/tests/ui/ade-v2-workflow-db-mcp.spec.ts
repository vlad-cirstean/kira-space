import type { Page } from '@playwright/test';
import { expect, test } from './fixtures';
import { openSettings } from './studio/support/settings';
import {
  type LibraryFx,
  openAdvanced,
  openLibraryStep,
  pickLibraryStep,
  SCRIPTS,
  savedStep,
} from './support/adeV2';
import { contract } from './support/contract';

// The Kira database tools option of a workflow step. Backend half adeflow TestDbMcpStep (contract
// ade-db-mcp-step).

const t = (id: string) => `[data-testid="${id}"]`;

interface SavedStep {
  id: string;
  session: boolean;
  smartScript: string;
  dbMcp: boolean;
}
const dbMcp = (page: Page) => page.locator(t('ade-wf-step-db-mcp'));

test('contract: a saved step shows the option on, and ticking it on another step saves dbMcp', async ({
  relaunch,
}) => {
  const base = contract<LibraryFx>('ade-db-mcp-step', 'AdeTaskService.Workflows');
  const { window: page, control } = await openLibraryStep(relaunch, ['withdb', 'plain'], [], base);
  await openAdvanced(page);
  await expect(dbMcp(page)).toBeChecked();
  await pickLibraryStep(page, 'plain');
  await openAdvanced(page);
  await expect(dbMcp(page)).not.toBeChecked();
  await dbMcp(page).click();
  const out = await savedStep<SavedStep>(page, control, 1);
  expect(out.step).toMatchObject({ id: 'plain', dbMcp: true });
});

test('a smart script step has no option and switching to one clears it', async ({ relaunch }) => {
  const { window: page, control } = await openLibraryStep(relaunch, ['plan'], [SCRIPTS]);
  await openAdvanced(page);
  await dbMcp(page).click();
  await expect(dbMcp(page)).toBeChecked();
  await page.locator(t('ade-wf-step-mode-smart')).click();
  await expect(dbMcp(page)).toHaveCount(0);
  const out = await savedStep<SavedStep>(page, control, 1);
  expect(out.step).toMatchObject({ dbMcp: false });
  expect(out.step.smartScript).not.toBe('');
});

test('a manual step shows the option only with a session; a new session starts with it on', async ({
  relaunch,
}) => {
  const { window: page, control } = await openLibraryStep(relaunch, ['spec']);
  await openAdvanced(page);
  await dbMcp(page).click();
  await expect(dbMcp(page)).toBeChecked();
  await page.locator(t('ade-wf-step-session')).click();
  await expect(dbMcp(page)).toHaveCount(0);
  await page.locator(t('ade-wf-step-session')).click();
  await openAdvanced(page);
  await expect(dbMcp(page)).toBeChecked();
  const out = await savedStep<SavedStep>(page, control, 1);
  expect(out.step).toMatchObject({ session: true, dbMcp: true });
});

test('the Studio MCP settings say step sessions get their own access', async ({ relaunch }) => {
  const { window: page } = await relaunch();
  await openSettings(page);
  await page.click('[data-testid="settings-section-Studio MCP"]');
  await expect(page.locator(t('dbmcp-sessions-hint'))).toHaveText(
    'Workflow steps with Kira database tools on get their own access, even with this off.',
  );
});
