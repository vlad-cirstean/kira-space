import type { QuitStatus } from '@shared/domain/prompts';
import { type SessionRestoreState, sessionRestoreStateSchema } from '@shared/domain/sessionRestore';
import { emitPrompts, routed, showConfirmDialog } from '@workbench/testing/ui/prompts';
import { expect, look, part, test } from '../ui/fixtures';
import { contract } from '../ui/support/contract';
import { IPC } from '../ui/support/ipcChannels';
import { emitWailsEvent } from '../ui/support/mockRuntime';
import { openRepoTerminal, repoTerminalControl } from '../ui/support/repoTerminal';

// The window's own surfaces at rest: what no module draws.

test('command palette', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: [] });
  await emitWailsEvent(page, IPC.commandPalette, undefined);
  await expect(page.locator('[data-testid="command-palette-item"]').first()).toBeVisible();
  await look(page.locator('[data-slot="dialog-content"]'), 'palette.png', { picture: false });
});

test('config sync toast', async ({ relaunch }) => {
  const sha = 'a1b2c3d4e5f60718293a4b5c6d7e8f9012345678';
  const { window: page } = await relaunch({
    control: [
      {
        channel: IPC.configSyncStatus,
        response: {
          ...contract<Record<string, unknown>>('config-sync', 'ConfigSyncService.Status'),
          url: 'https://example.com/team/kira-config.git',
          fetched: sha,
          fetchedAt: '2026-01-01T10:00:00Z',
          appliedAt: '',
          showToast: true,
        },
      },
    ],
  });
  const toast = page.locator('[data-testid="config-sync-toast"]');
  await expect(toast).toBeVisible();
  await look(toast, 'toast.png', { picture: false });
});

test('quit confirm dialog', async ({ relaunch }) => {
  const { window: page } = await relaunch({
    control: [
      {
        channel: IPC.lifecycleQuitStatus,
        response: contract<QuitStatus>('quit-confirm', 'LifecycleService.QuitStatus#runner'),
      },
    ],
  });
  const dialog = await showConfirmDialog(page, routed('quit', 'app'));
  await look(dialog, 'confirm.png', { picture: false });
});

test('update dialog', async ({ relaunch }) => {
  const { window: page } = await relaunch({
    control: [
      {
        channel: IPC.updateStatus,
        response: {
          updateAvailable: true,
          currentVersion: '1.2.0',
          targetVersion: '1.3.0',
          newestVersion: '1.3.0',
          installLogPath: '/tmp/kira-space-update.log',
        },
      },
    ],
  });
  await emitPrompts(page, [routed('update', '1.3.0')]);
  const dialog = page.locator('[data-testid="update-dialog"]');
  await expect(dialog).toBeVisible();
  await look(dialog, 'update-dialog.png', { picture: false });
});

test('restore offer', async ({ relaunch }) => {
  const state: SessionRestoreState = contract(
    'session-restore',
    'SessionRestoreService.State#afterQuit',
    { schema: sessionRestoreStateSchema },
  );
  const { window: page } = await relaunch({
    control: [
      { channel: IPC.sessionRestoreState, response: state },
      { channel: IPC.sessionRestoreClaim, response: true },
    ],
  });
  const dialog = page.locator('[data-testid="restore-dialog"]');
  await expect(dialog).toBeVisible();
  await look(dialog, 'restore-offer.png', { picture: false });
});

test('repository terminal', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: repoTerminalControl() });
  await openRepoTerminal(page);
  const host = page.locator('[data-testid="repo-terminal-host"]');
  await expect(host.locator(part('terminal-rows'))).toBeVisible();
  await look(host, 'terminal.png', { picture: false });
});
