import { expect, filesTest, part } from './fixtures';
import { contract } from './support/contract';
import { repoOpenOk } from './support/gitStreamMock';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';
import { emitWailsEvent } from './support/mockRuntime';
import { filesWindowControl } from './support/repoFiles';
import { repoTab } from './support/repoRows';

// The backend is replaced under a window with unsaved edits. Only the desktop app does that: `@gpui`.
const read = contract<{ text: string }>('repo-file-edit', 'CodeWorkspaceService.ReadFileForEdit');
const REPO = {
  id: 'repo-1',
  name: 'demo-repo',
  root: '/tmp/demo-repo',
  repoId: '/tmp/demo-repo',
  sortOrder: 1,
  color: 'none',
  createdAt: '2026-01-01T00:00:00.000Z',
  hidden: false,
};

filesTest(
  'a restarted backend keeps unsaved edits and is read again @gpui',
  async ({ relaunch }) => {
    const { window: page, control } = await relaunch({
      control: filesWindowControl(
        REPO,
        ['a.ts'],
        [
          {
            channel: IPC.codeWorkspaceReadFile,
            args: { id: REPO.id, path: 'a.ts' },
            response: {
              kind: 'found',
              text: read.text,
              bytes: read.text.length,
              limitBytes: 8 * 1024 * 1024,
              language: 'go',
            },
          },
          {
            channel: IPC.codeWorkspaceReadFileForEdit,
            args: { id: REPO.id, path: 'a.ts' },
            response: read,
          },
        ],
      ),
      gitStream: { repoId: REPO.repoId, extraResults: { 'repo.open': repoOpenOk(REPO) } },
    });
    const lines = page.locator(`[data-testid="repo-file-editor"] ${part('editor-lines')}`);
    await page.locator('[data-testid="repo-file-edit"]').click();
    await lines.click();
    await page.keyboard.press('ControlOrMeta+End');
    await page.keyboard.type('unsaved');
    await expect(page.locator('[data-testid="repo-file-modified"]')).toBeVisible();
    const listed = calls(control, IPC.codeWorkspaceListRepos).length;

    await emitWailsEvent(page, 'shell:backendRestarted', null);

    await expect
      .poll(() => calls(control, IPC.codeWorkspaceListRepos).length)
      .toBeGreaterThan(listed);
    await expect(lines).toContainText('unsaved');
    await expect(page.locator('[data-testid="repo-file-modified"]')).toBeVisible();
    await expect(repoTab(page, 'repo-file').locator('[data-testid="tab-badge"]')).toBeVisible();
    expect(calls(control, IPC.codeWorkspaceWriteFile)).toHaveLength(0);
  },
);
