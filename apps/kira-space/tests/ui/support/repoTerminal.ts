import type { UiPage } from '@workbench/testing/ui/driver/api';
import type { ControlSnapshot } from '../../ipc/support/types';
import { installGitStreamMock } from './gitStreamMock';
import { IPC } from './ipcChannels';
import { repoRowById } from './repoRows';

export const TERMINAL_REPO = {
  id: 'repo-1',
  name: 'demo-repo',
  root: '/tmp/demo-repo',
  repoId: '/tmp/demo-repo',
  sortOrder: 1,
  color: 'none',
  createdAt: '2026-01-01T00:00:00.000Z',
  hidden: false,
};

/** Mock control for one repo whose new terminal opens; `extra` adds the channels a spec drives. */
export function repoTerminalControl(...extra: ControlSnapshot[]): ControlSnapshot[] {
  return [
    { channel: IPC.codeWorkspaceListRepos, response: [TERMINAL_REPO] },
    { channel: IPC.terminalOpen, response: { shell: '/bin/zsh' } },
    ...extra,
  ];
}

export async function openRepoTerminal(page: UiPage): Promise<void> {
  // Opening the repository opens its graph, which asks for git.
  await installGitStreamMock(page, TERMINAL_REPO.repoId);
  await repoRowById(page, TERMINAL_REPO.id).click();
  await page.locator('[data-testid="tab-strip-new"]').click();
}
