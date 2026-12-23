import { expect } from '@workbench/testing/ui/driver/expect';
import { test } from './fixtures';
import { contract } from './support/contract';
import { gitStreamParams, gitStreamRequests } from './support/gitStreamMock';
import {
  COMMIT_DETAIL,
  openPortGraph,
  PICKER_RESULTS,
  rootRow,
  SHA_A,
  singleRowChunks,
} from './support/gitUiPortFixtures';

// Frontend half of flows/gitflow/misc_test.go TestRepoSettingsDialogPatch.

type Settings = Record<string, unknown>;
const BEFORE = contract<Settings>('git-repo-settings', 'git:repoSettings.get#before');
const AFTER = contract<Settings>('git-repo-settings', 'git:repoSettings.set#dialog');

const CANDIDATES = 'Candidate base branches (one per line, tried in order)';
const EDITED = [
  'kiraSpace.review.baseCandidates',
  'kiraSpace.pull.strategy',
  'kiraSpace.checkout.autoStash',
];

async function openDialog(relaunch: Parameters<typeof openPortGraph>[0]) {
  const page = await openPortGraph(relaunch, {
    chunks: singleRowChunks([rootRow(SHA_A, COMMIT_DETAIL.subject)]),
    results: {
      ...PICKER_RESULTS,
      'repoSettings.get': BEFORE,
      'repoSettings.set': AFTER,
    },
  });
  await page.locator('[data-testid="repo-settings-button"]').click();
  await expect(page.getByRole('dialog')).toBeVisible();
  return page;
}

test('Save sends only the edited leaves', async ({ relaunch }) => {
  const page = await openDialog(relaunch);
  const dialog = page.getByRole('dialog');
  await dialog.getByLabel(CANDIDATES).fill('develop\nmain');
  await dialog.getByRole('checkbox', { name: /Automatically stash/ }).uncheck();
  await dialog.getByRole('button', { name: 'Rebase', exact: true }).click();
  await dialog.getByRole('button', { name: 'Save' }).click();
  await expect(dialog).toHaveCount(0);

  const [params] = (await gitStreamParams(page, 'repoSettings.set')) as { patch: Settings }[];
  expect(params.patch).toEqual(Object.fromEntries(EDITED.map((k) => [k, AFTER[k]])));
});

test('a reverted edit is not dirty', async ({ relaunch }) => {
  const page = await openDialog(relaunch);
  const dialog = page.getByRole('dialog');
  const candidates = dialog.getByLabel(CANDIDATES);
  await candidates.fill('develop');
  await candidates.fill((BEFORE['kiraSpace.review.baseCandidates'] as string[]).join('\n'));
  await page.keyboard.press('Escape');
  await expect(dialog).toHaveCount(0);

  await page.locator('[data-testid="repo-settings-button"]').click();
  await dialog.getByRole('button', { name: 'Rebase', exact: true }).click();
  await dialog.getByRole('button', { name: /^Auto/ }).click();
  await dialog.getByRole('button', { name: 'Save' }).click();
  await expect(dialog).toHaveCount(0);
  expect(await gitStreamRequests(page)).not.toContain('repoSettings.set');
});
